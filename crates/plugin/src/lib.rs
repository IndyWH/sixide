//! Sixide as a plugin.
//!
//! It is written as a CLAP plugin. The clap-wrapper exports the same plugin as VST3 and, on a Mac,
//! as an Audio Unit.

mod window;

use std::{
    ffi::CStr,
    fmt::Write as _,
    io::{Read, Write as _},
    sync::{
        Arc,
        atomic::{AtomicU32, Ordering::*},
    },
};

use crossbeam_queue::ArrayQueue;
use clack_extensions::{
    audio_ports::*, gui::PluginGui, note_ports::*, params::*, state::*, voice_info::*,
};
use clack_plugin::{
    events::{
        event_types::{MidiEvent, ParamGestureBeginEvent, ParamGestureEndEvent, ParamValueEvent, TransportFlags},
        spaces::CoreEventSpace,
    },
    plugin::features::{INSTRUMENT, STEREO, SYNTHESIZER},
    prelude::*,
};
use sixide_core::{
    AudioCore, HostEvent, Shared as State, Transport, own,
    engine::{Event as SynthEvent, MAX_VOICES, Synth},
    params::{Kind, index, params, voice_count},
};

pub struct Sixide;

/// What all threads can reach.
pub struct Shared<'a> {
    state: Arc<State>,
    spare: Arc<Spare>,
    host: HostSharedHandle<'a>,
}

/// How a synth with other settings reaches the audio thread, which must not build one itself. The one it
/// takes the place of comes back the same way, to be freed elsewhere.
pub struct Spare {
    /// The sample rate now, or 0 while no audio thread runs.
    rate: AtomicU32,
    fresh: ArrayQueue<Box<Synth>>,
    used: ArrayQueue<Box<Synth>>,
}

impl Spare {
    fn new() -> Arc<Self> {
        Arc::new(Self { rate: AtomicU32::new(0), fresh: ArrayQueue::new(1), used: ArrayQueue::new(4) })
    }

    /// Builds a synth with the settings as they are now and offers it. Call from the window.
    pub(crate) fn offer(&self, state: &State) {
        while self.used.pop().is_some() {}
        let rate = f32::from_bits(self.rate.load(Acquire));
        // Without an audio thread there is nothing to do: the next one reads the settings at its start.
        if rate > 0.0 {
            self.fresh.force_push(Box::new(sixide_core::audio::new_synth(state, rate)));
        }
    }
}

pub struct MainThread<'a> {
    shared: &'a Shared<'a>,
    host: HostMainThreadHandle<'a>,
    params: Option<HostParams>,
    host_state: Option<HostState>,
    pub(crate) window: window::Slot,
}

pub struct Processor<'a> {
    core: AudioCore,
    shared: &'a Shared<'a>,
    /// Room for the short MIDI messages of one buffer.
    midi: Box<[[u8; 3]; MAX_EVENTS]>,
}

/// More events than this in one buffer are left out.
const MAX_EVENTS: usize = 1024;

impl<'a> PluginShared<'a> for Shared<'a> {}

impl Plugin for Sixide {
    type AudioProcessor<'a> = Processor<'a>;
    type Shared<'a> = Shared<'a>;
    type MainThread<'a> = MainThread<'a>;

    fn declare_extensions(builder: &mut PluginExtensions<Self>, _shared: Option<&Shared>) {
        builder
            .register::<PluginAudioPorts>()
            .register::<PluginNotePorts>()
            .register::<PluginParams>()
            .register::<PluginState>()
            .register::<PluginVoiceInfo>()
            .register::<PluginGui>();
    }
}

impl DefaultPluginFactory for Sixide {
    fn get_descriptor() -> PluginDescriptor {
        PluginDescriptor::new("io.github.indywh.sixide", "Sixide")
            .with_vendor("Sixide")
            .with_version(env!("CARGO_PKG_VERSION"))
            .with_description("Six-voice analogue synthesizer: Ultramaster KR-106, rewritten in Rust")
            .with_features([INSTRUMENT, SYNTHESIZER, STEREO])
    }

    fn new_shared(host: HostSharedHandle<'_>) -> Result<Shared<'_>, PluginError> {
        Ok(Shared { state: State::new(), spare: Spare::new(), host })
    }

    fn new_main_thread<'a>(
        host: HostMainThreadHandle<'a>,
        shared: &'a Shared<'a>,
    ) -> Result<MainThread<'a>, PluginError> {
        sixide_core::Settings::load().apply(&shared.state);
        // If the file cannot be read, the window says so when it opens.
        let _ = own::load(&shared.state);
        Ok(MainThread {
            shared,
            params: host.get_extension(),
            host_state: host.get_extension(),
            host,
            window: Default::default(),
        })
    }
}

impl<'a> PluginMainThread<'a, Shared<'a>> for MainThread<'a> {
    fn on_main_thread(&self) {
        self.window.main_thread();
        let state = &self.shared.state;
        if state.rescan.swap(false, AcqRel) {
            if let Some(p) = &self.params {
                p.rescan(&self.host, ParamRescanFlags::VALUES);
            }
            if let Some(s) = &self.host_state {
                s.mark_dirty(&self.host);
            }
        }
        if !state.host_events.is_empty() {
            if let Some(p) = &self.params {
                p.request_flush(&self.shared.host);
            }
        }
    }
}

impl MainThread<'_> {
    pub(crate) fn state(&self) -> &Arc<State> {
        &self.shared.state
    }

    pub(crate) fn spare(&self) -> &Arc<Spare> {
        &self.shared.spare
    }

    pub(crate) fn host(&self) -> HostSharedHandle<'_> {
        self.shared.host
    }
}

impl<'a> PluginAudioProcessor<'a, Shared<'a>, MainThread<'a>> for Processor<'a> {
    fn activate(
        _host: HostAudioProcessorHandle<'a>,
        _main: &MainThread<'a>,
        shared: &'a Shared<'a>,
        config: PluginAudioConfiguration,
    ) -> Result<Self, PluginError> {
        // Built from the settings as they are now, so one that waits is no longer needed.
        while shared.spare.fresh.pop().is_some() {}
        shared.spare.rate.store((config.sample_rate as f32).to_bits(), Release);
        Ok(Self {
            core: AudioCore::new(shared.state.clone(), config.sample_rate),
            shared,
            midi: Box::new([[0; 3]; MAX_EVENTS]),
        })
    }

    fn process(&mut self, process: Process, mut audio: Audio, events: Events) -> Result<ProcessStatus, PluginError> {
        take_params(&self.shared.state, events.input);
        self.take_synth();

        // Short messages come by value, so they are laid out in `midi` first and pointed to after.
        let mut count = 0;
        for event in events.input {
            if let Some(m) = event.as_core_event().and_then(|e| short_message(&e)) {
                if count < MAX_EVENTS {
                    self.midi[count] = m;
                    count += 1;
                }
            }
        }
        let mut list = [SynthEvent { at: 0, data: &[] }; MAX_EVENTS];
        let (mut n, mut next) = (0, 0);
        for event in events.input {
            let Some(core) = event.as_core_event() else { continue };
            let data: &[u8] = if let CoreEventSpace::MidiSysEx(e) = core {
                // SAFETY: the host keeps the data alive until this call to `process` returns.
                unsafe { e.data() }
            } else if short_message(&core).is_some() && next < count {
                next += 1;
                &self.midi[next - 1]
            } else {
                continue;
            };
            if n < MAX_EVENTS {
                list[n] = SynthEvent { at: event.header().time() as usize, data };
                n += 1;
            }
        }

        let mut port = audio.output_port(0).ok_or(PluginError::Message("no output"))?;
        let mut channels = port.channels()?.into_f32().ok_or(PluginError::Message("not 32-bit samples"))?;
        let mut sides = channels.iter_mut();
        let (Some(left), Some(right)) = (sides.next(), sides.next()) else {
            return Err(PluginError::Message("the output is not stereo"));
        };
        self.core.process_in_song([left, right], &list[..n], &transport(&process));

        give_params(&self.shared.state, events.output);
        if self.shared.state.rescan.load(Acquire) {
            self.shared.host.request_callback();
        }
        // Always awake: like the hardware it hisses a little, and that should not come and go.
        Ok(ProcessStatus::Continue)
    }

    fn reset(&mut self) {
        self.core.reset();
    }

    fn deactivate(self, _main: &MainThread<'a>) {
        self.shared.spare.rate.store(0, Release);
    }
}

impl Processor<'_> {
    /// Takes over a synth that was built with other settings.
    fn take_synth(&mut self) {
        let spare = &self.shared.spare;
        // With no room to give the old one back, it waits.
        if spare.used.is_full() {
            return;
        }
        if let Some(mut synth) = spare.fresh.pop() {
            if synth.sample_rate() == self.core.synth.sample_rate() {
                self.core.change_synth(&mut synth);
            }
            let _ = spare.used.push(synth);
        }
    }
}

/// The song's tempo and position, as far as the host gives them.
fn transport(process: &Process) -> Transport {
    let Some(t) = process.transport else { return Transport::default() };
    let has = |f| t.flags.contains(f);
    Transport {
        tempo: has(TransportFlags::HAS_TEMPO).then_some(t.tempo),
        beat: (has(TransportFlags::HAS_BEATS_TIMELINE) && has(TransportFlags::IS_PLAYING))
            .then(|| t.song_pos_beats.to_float()),
    }
}

/// The MIDI form of an event that has one, apart from sysex.
fn short_message(e: &CoreEventSpace) -> Option<[u8; 3]> {
    let key = |p: Pckn| -> Option<(u8, u8)> {
        let channel = p.channel.into_specific().unwrap_or(0) as u8 & 15;
        Some((channel, u8::try_from(p.key.into_specific()?).ok().filter(|k| *k < 128)?))
    };
    match e {
        CoreEventSpace::Midi(m) => Some(MidiEvent::data(m)),
        CoreEventSpace::NoteOn(n) => {
            let (channel, key) = key(n.pckn())?;
            Some([0x90 | channel, key, (n.velocity() * 127.0).round().clamp(1.0, 127.0) as u8])
        }
        CoreEventSpace::NoteOff(n) => key(n.pckn()).map(|(channel, key)| [0x80 | channel, key, 0]),
        // A choke silences one note at once; letting it go is the nearest thing this synth has.
        CoreEventSpace::NoteChoke(n) => key(n.pckn()).map(|(channel, key)| [0x80 | channel, key, 0]),
        _ => None,
    }
}

fn id(i: usize) -> ClapId {
    ClapId::new(i as u32)
}

fn take_params(state: &State, input: &InputEvents) {
    for event in input {
        if let Some(CoreEventSpace::ParamValue(e)) = event.as_core_event() {
            if let Some(id) = e.param_id() {
                state.set_from_host(id.get() as usize, e.value() as f32);
            }
        }
    }
}

fn give_params(state: &State, output: &mut OutputEvents) {
    while let Some(e) = state.host_events.pop() {
        let _ = match e {
            HostEvent::Begin(i) => output.try_push(ParamGestureBeginEvent::new(0, id(i))),
            HostEvent::Value(i, v) => output.try_push(ParamValueEvent::new(0, id(i), Pckn::match_all(), v as f64)),
            HostEvent::End(i) => output.try_push(ParamGestureEndEvent::new(0, id(i))),
        };
    }
}

impl PluginMainThreadParams for MainThread<'_> {
    fn count(&self) -> u32 {
        params().len() as u32
    }

    fn get_info(&self, index: u32, info: &mut ParamInfoWriter) {
        let Some(p) = params().get(index as usize) else { return };
        let mut flags = ParamInfoFlags::IS_AUTOMATABLE | ParamInfoFlags::REQUIRES_PROCESS;
        if p.is_stepped() {
            flags |= ParamInfoFlags::IS_STEPPED;
        }
        if matches!(p.kind, Kind::Choice(_)) {
            flags |= ParamInfoFlags::IS_ENUM;
        }
        info.set(&ParamInfo {
            id: id(index as usize),
            flags,
            cookie: Default::default(),
            name: p.name.as_bytes(),
            module: p.group.as_bytes(),
            min_value: p.min as f64,
            max_value: p.max as f64,
            default_value: p.default as f64,
        });
    }

    fn get_value(&self, id: ClapId) -> Option<f64> {
        let i = id.get() as usize;
        (i < params().len()).then(|| self.shared.state.value(i) as f64)
    }

    fn value_to_text(&self, id: ClapId, value: f64, writer: &mut ParamDisplayWriter) -> core::fmt::Result {
        let p = params().get(id.get() as usize).ok_or(core::fmt::Error)?;
        writer.write_str(&p.show(p.snap(value as f32)))
    }

    fn text_to_value(&self, id: ClapId, text: &CStr) -> Option<f64> {
        params().get(id.get() as usize)?.read(text.to_str().ok()?).map(|v| v as f64)
    }

    fn flush(&self, input: &InputEvents, output: &mut OutputEvents) {
        take_params(&self.shared.state, input);
        give_params(&self.shared.state, output);
    }
}

impl PluginAudioProcessorParams for Processor<'_> {
    fn flush(&mut self, input: &InputEvents, output: &mut OutputEvents) {
        take_params(&self.shared.state, input);
        give_params(&self.shared.state, output);
    }
}

impl PluginStateImpl for MainThread<'_> {
    fn save(&self, output: &mut clack_plugin::stream::OutputStream) -> Result<(), PluginError> {
        output.write_all(&self.shared.state.save_state())?;
        Ok(())
    }

    fn load(&self, input: &mut clack_plugin::stream::InputStream) -> Result<(), PluginError> {
        let mut data = Vec::new();
        input.read_to_end(&mut data)?;
        self.shared.state.load_state(&data).map_err(|_| PluginError::Message("the saved state could not be read"))?;
        self.shared.state.rescan.store(false, Release);
        if let Some(p) = &self.params {
            p.rescan(&self.host, ParamRescanFlags::VALUES);
        }
        Ok(())
    }
}

impl PluginAudioPortsImpl for MainThread<'_> {
    fn count(&self, is_input: bool) -> u32 {
        !is_input as u32
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut AudioPortInfoWriter) {
        if index == 0 && !is_input {
            writer.set(&AudioPortInfo {
                id: ClapId::new(0),
                name: b"Output",
                channel_count: 2,
                flags: AudioPortFlags::IS_MAIN,
                port_type: Some(AudioPortType::STEREO),
                in_place_pair: None,
            });
        }
    }
}

impl PluginNotePortsImpl for MainThread<'_> {
    fn count(&self, is_input: bool) -> u32 {
        is_input as u32
    }

    fn get(&self, index: u32, is_input: bool, writer: &mut NotePortInfoWriter) {
        if index == 0 && is_input {
            writer.set(&NotePortInfo {
                id: ClapId::new(1),
                name: b"MIDI in",
                supported_dialects: NoteDialects::CLAP | NoteDialects::MIDI,
                preferred_dialect: Some(NoteDialect::Midi),
            });
        }
    }
}

impl PluginVoiceInfoImpl for MainThread<'_> {
    fn get(&self) -> Option<VoiceInfo> {
        let now = voice_count(self.shared.state.value(index::VOICES));
        Some(VoiceInfo { voice_count: now as u32, voice_capacity: MAX_VOICES as u32, flags: VoiceInfoFlags::empty() })
    }
}

clack_export_entry!(SinglePluginEntry<Sixide>);
clap_wrapper::export_vst3!();
clap_wrapper::export_auv2!();
