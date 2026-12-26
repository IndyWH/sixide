// Plays a scenario file through the original KR-106 engine and writes the raw samples.
// The file format is described in README.md. Compile with the KR-106 folder as an include path:
//   g++ -std=c++17 -O2 -I ultramaster_kr106 kr106_driver.cpp -o kr106_driver
//
// The steps around the engine (defaults, loading a sound) follow KR-106's PluginProcessor.cpp.
#include <chrono>
#include <cstdio>
#include <fstream>
#include <map>
#include <memory>
#include <sstream>
#include <string>
#if defined(__SSE__)
#include <xmmintrin.h>
#endif
#include "Source/DSP/KR106_DSP.h"
#include "Source/KR106_Presets_JUCE.h"

// Our names for KR-106's parameters, with its numbers and the values its plugin starts with.
struct P { const char* name; int id; float def; };
static const P kParams[] = {
  {"bend_dco", 0, 0.f}, {"bend_vcf", 1, 0.f}, {"lfo_rate", 3, 0.24f}, {"lfo_delay", 4, 0.f},
  {"vibrato", 5, 0.f}, {"width", 6, 0.5f}, {"sub", 7, 1.f}, {"noise", 8, 0.f}, {"hpf", 9, 1.f},
  {"cutoff", 10, 1.f}, {"resonance", 11, 0.f}, {"vcf_env", 12, 0.f}, {"vcf_lfo", 13, 0.f}, {"vcf_keys", 14, 0.f},
  {"level", 15, 0.5f}, {"attack", 16, 0.25f}, {"decay", 17, 0.25f}, {"sustain", 18, 0.9f}, {"release", 19, 0.25f},
  {"hold", 21, 0.f}, {"pulse_on", 23, 1.f}, {"saw_on", 24, 1.f}, {"sub_on", 25, 1.f}, {"chorus1", 27, 1.f}, {"chorus2", 28, 0.f},
  {"octave", 29, 1.f}, {"lfo_mode", 32, 0.f}, {"width_mode", 33, 1.f}, {"env_down", 34, 0.f}, {"gate", 35, 1.f},
  {"bender", 36, 0.f}, {"tune", 37, 0.f}, {"keys", 39, 1.f}, {"glide", 40, 0.f}, {"bend_lfo", 42, 0.f}, {"model", 43, 1.f},
};
static bool live(int i) { return i <= 2 || (i >= 20 && i <= 22) || i == 26 || i == 30 || i == 31 || i >= 36; }

int main(int argc, char** argv)
{
  std::ifstream in(argv[1]);
  FILE* out = fopen(argv[2], "wb");
  float rate = 48000.f;
  int block = 64;
  auto dsp = std::make_unique<KR106DSP<float>>(6);
  double spent = 0;
  std::string line;
  std::vector<float> l, r, both;
  while (std::getline(in, line))
  {
    std::istringstream s(line);
    std::string c;
    if (!(s >> c)) continue;
    if (c == "rate") s >> rate;
    else if (c == "block") s >> block;
    else if (c == "ftz") {
#if defined(__SSE__)
      _mm_setcsr(_mm_getcsr() | 0x8040);
#endif
    }
    else if (c == "start") {
      int oversample = 2, wave = 1;
      s >> oversample >> wave;
      dsp->SetOversample(oversample);
      dsp->Reset(rate, block);
      dsp->mMasterVol = dsp->mMasterVolSmooth = 0.25f;
      dsp->mVcaLevelSmooth = dsp->mVcaLevel;
      dsp->SetDriftAmount(0.25f);
      for (auto& p : kParams) dsp->SetParam(p.id, p.def);
      dsp->ForEachVoice([&](auto& v) { v.mOscMode = wave; });
    }
    else if (c == "set") {
      std::string n; double v; s >> n >> v;
      bool found = false;
      for (auto& p : kParams) if (n == p.name) { dsp->SetParam(p.id, (float)v); found = true; }
      if (!found) { fprintf(stderr, "no %s\n", n.c_str()); return 1; }
    }
    else if (c == "sound") {
      int n; s >> n;
      auto& p = kFactoryPresets[n];
      dsp->SetParam(43, p.values[43]);
      for (int i = 0; i < 44; i++) {
        if (live(i)) continue;
        bool whole = i == 9 || i == 23 || i == 24 || i == 25 || i == 27 || i == 28 || i == 29 || i == 32 || i == 33 || i == 34 || i == 35;
        float v = whole ? p.values[i] : p.values[i] / 127.f;
        if (i == 5 && n >= 128) v = kr106::Voice<float>::dcoLfoDepth106_inverseTaper(v);
        if (i == 6 && p.values[43]) v = std::min(1.f, v * (127.f / 105.f));
        dsp->SetParam(i, v);
      }
    }
    else if (c == "voices") { int n; s >> n; dsp->SetActiveVoices(n); }
    else if (c == "velocity") { int n; s >> n; dsp->mIgnoreVelocity = !n; }
    else if (c == "retrigger") { int n; s >> n; dsp->mMonoRetrigger = n; }
    else if (c == "age") { float v; s >> v; dsp->SetDriftAmount(v); }
    else if (c == "volume") { float v; s >> v; dsp->mMasterVol = v * v; }
    else if (c == "transpose") { int n; s >> n; dsp->SetKeyTranspose(n); }
    else if (c == "wheel") { int v; s >> v; dsp->ControlChange(1, v / 127.f); }
    else if (c == "on") { int n, v; s >> n >> v; dsp->NoteOn(n, v); }
    else if (c == "off") { int n; s >> n; dsp->NoteOff(n); }
    else if (c == "panic") dsp->AllNotesOff();
    else if (c == "run") {
      int n; s >> n;
      l.resize(block); r.resize(block); both.resize(2 * block);
      for (int b = 0; b < n; b++) {
        float* o[2] = {l.data(), r.data()};
        auto t = std::chrono::steady_clock::now();
        dsp->ProcessBlock(nullptr, o, 2, block);
        spent += std::chrono::duration<double>(std::chrono::steady_clock::now() - t).count();
        for (int i = 0; i < block; i++) { both[2 * i] = l[i]; both[2 * i + 1] = r[i]; }
        fwrite(both.data(), 4, both.size(), out);
      }
    }
    else { fprintf(stderr, "what is %s\n", c.c_str()); return 1; }
  }
  fclose(out);
  fprintf(stderr, "seconds %f\n", spent);
}
