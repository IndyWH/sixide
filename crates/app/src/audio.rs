//! The sound card.

use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering::*},
    },
    time::{Duration, Instant},
};

use cpal::{
    BufferSize, Device, ErrorKind, FromSample, SampleFormat, SizedSample, Stream, StreamConfig,
    traits::{DeviceTrait, HostTrait, StreamTrait},
};
use sixide_core::{AudioCore, Settings, Shared};
use eframe::egui;

use crate::limiter::Limiter;

/// 256 samples is about 5 ms at 48 kHz.
pub const DEFAULT_BUFFER: u32 = 256;
/// The most samples rendered in one go, whatever the sound card asks for.
const CHUNK: usize = 1024;

pub struct Output {
    stream: Option<Stream>,
    names: Vec<String>,
    status: String,
    /// Set by the audio system when the device goes away.
    lost: Arc<AtomicBool>,
    opened: Instant,
    /// To wake the window, which sleeps when nothing moves.
    window: egui::Context,
}

/// How long to wait before a device that failed is tried again.
const REST: Duration = Duration::from_millis(500);

fn name(d: &Device) -> Option<String> {
    d.description().ok().map(|d| d.name().to_string())
}

impl Output {
    pub fn new(shared: &Arc<Shared>, settings: &Settings, window: &egui::Context) -> Self {
        let mut o = Self {
            stream: None,
            names: Vec::new(),
            status: String::new(),
            lost: Default::default(),
            opened: Instant::now(),
            window: window.clone(),
        };
        o.open(shared, settings);
        o
    }

    pub fn names(&mut self) -> &[String] {
        if self.names.is_empty() {
            self.refresh();
        }
        &self.names
    }

    pub fn refresh(&mut self) {
        let host = cpal::default_host();
        self.names = host.output_devices().map(|d| d.filter_map(|d| name(&d)).collect()).unwrap_or_default();
        self.names.sort();
        self.names.dedup();
    }

    pub fn status(&self) -> &str {
        &self.status
    }

    /// Opens the device again if it was unplugged or gave up. Keys that are down carry on.
    pub fn recover(&mut self, shared: &Arc<Shared>, settings: &Settings) {
        if self.lost.load(Acquire) {
            match REST.checked_sub(self.opened.elapsed()) {
                Some(rest) => self.window.request_repaint_after(rest),
                None => self.open(shared, settings),
            }
        }
    }

    pub fn open(&mut self, shared: &Arc<Shared>, settings: &Settings) {
        self.stream = None; // the old stream has to let go of the device first
        self.lost.store(false, Release);
        self.opened = Instant::now();
        match self.try_open(shared, settings) {
            Ok((stream, status)) => {
                self.stream = Some(stream);
                self.status = status;
            }
            Err(e) => self.status = format!("No sound: {e}"),
        }
    }

    fn try_open(&self, shared: &Arc<Shared>, settings: &Settings) -> Result<(Stream, String), String> {
        let host = cpal::default_host();
        let chosen = settings
            .audio_output
            .as_ref()
            .and_then(|want| host.output_devices().ok()?.find(|d| name(d).as_ref() == Some(want)));
        let device = chosen.or_else(|| host.default_output_device()).ok_or("there is no sound card.")?;
        let default = device.default_output_config().map_err(|e| e.to_string())?;
        let mut config: StreamConfig = default.into();
        config.channels = config.channels.max(1);
        let size = settings.buffer_size.unwrap_or(DEFAULT_BUFFER);

        // Not every device takes every size; its own choice always works.
        let mut last = String::new();
        for buffer in [BufferSize::Fixed(size), BufferSize::Default] {
            config.buffer_size = buffer;
            let made = match default.sample_format() {
                SampleFormat::I16 => self.build::<i16>(&device, config, shared),
                SampleFormat::I32 => self.build::<i32>(&device, config, shared),
                SampleFormat::U16 => self.build::<u16>(&device, config, shared),
                SampleFormat::U8 => self.build::<u8>(&device, config, shared),
                SampleFormat::I24 => self.build::<cpal::I24>(&device, config, shared),
                SampleFormat::F64 => self.build::<f64>(&device, config, shared),
                _ => self.build::<f32>(&device, config, shared),
            };
            match made.and_then(|s| s.play().map(|()| s)) {
                Ok(stream) => {
                    let samples = stream.buffer_size().unwrap_or(size);
                    let ms = samples as f64 * 1000.0 / config.sample_rate as f64;
                    let device = name(&device).unwrap_or_default();
                    let status = format!("Playing through {device} at {} Hz, {samples} samples ({ms:.1} ms).", config.sample_rate);
                    return Ok((stream, status));
                }
                Err(e) => last = e.to_string(),
            }
        }
        Err(last)
    }

    fn build<T: SizedSample + FromSample<f32>>(
        &self,
        device: &Device,
        config: StreamConfig,
        shared: &Arc<Shared>,
    ) -> Result<Stream, cpal::Error> {
        let mut core = AudioCore::again(shared.clone(), config.sample_rate as f64);
        let mut limiter = Limiter::new(config.sample_rate as f32);
        let channels = config.channels as usize;
        let (lost, window) = (self.lost.clone(), self.window.clone());
        let (mut left, mut right) = ([0f32; CHUNK], [0f32; CHUNK]);
        device.build_output_stream(
            config,
            move |out: &mut [T], _: &cpal::OutputCallbackInfo| {
                for part in out.chunks_mut(CHUNK * channels) {
                    let len = part.len() / channels;
                    let (left, right) = (&mut left[..len], &mut right[..len]);
                    core.process([left, right], &[]);
                    limiter.process(left, right);
                    for ((frame, l), r) in part.chunks_mut(channels).zip(left.iter()).zip(right.iter()) {
                        match frame {
                            [one] => *one = T::from_sample((l + r) * 0.5),
                            // The first two speakers; any others stay silent.
                            [a, b, others @ ..] => {
                                (*a, *b) = (T::from_sample(*l), T::from_sample(*r));
                                others.iter_mut().for_each(|x| *x = T::from_sample(0.0));
                            }
                            [] => {}
                        }
                    }
                }
            },
            move |e| {
                let passing = matches!(e.kind(), ErrorKind::Xrun | ErrorKind::RealtimeDenied);
                if !passing && !lost.swap(true, AcqRel) {
                    window.request_repaint();
                }
            },
            None,
        )
    }
}
