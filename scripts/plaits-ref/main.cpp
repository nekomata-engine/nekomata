// plaits-ref: host-side reference renderer for Mutable Instruments Plaits.
//
// Renders one Plaits engine (or the whole plaits::Voice) at 48 kHz with
// fixed settings and writes raw little-endian f32 samples, interleaved
// [out, aux] per frame, so a Rust port can be compared sample by sample.
//
// nekomata's Plaits port (src/plaits/) is tested against these recordings:
// `just plaits-fixtures <eurorack>` rebuilds this tool and rewrites
// tests/fixtures/plaits/. It links against the Plaits and stmlib sources of a
// pichenettes/eurorack checkout (MIT, Emilie Gillet) and is not part of the
// engine build.
//
// Usage: plaits-ref [options] -o out.f32
//   --model N        engine index in Plaits firmware 1.2 order (0..23), see --list
//   --mode engine|voice   engine: raw Engine::Render floats (default)
//                         voice:  full plaits::Voice (LPG, limiter, int16 out
//                                 converted back to float = short/32768;
//                                 note Voice negates the signal)
//   --note F         MIDI note (default 48 = C3, ~130.8 Hz)
//   --harmonics F --timbre F --morph F   0..1 (default 0.5)
//   --accent F       engine mode only, 0..1 (default 0.8 = Plaits unpatched)
//   --trigger none|gate   none: TRIGGER_UNPATCHED (free-running, default)
//                         gate: patched trigger, rising edge at --gate-on-ms,
//                               held until --gate-off-ms
//   --gate-on-ms F (default 0)  --gate-off-ms F (default 100)
//   --ms F           length in ms (default 500)
//   --block N        block size (default 12 = plaits::kBlockSize; <= 24)
//   --syx FILE       six-op only: DX7 32-voice bank (.syx, 4104 bytes, or raw
//                    4096-byte packed bank). Default: Plaits' bundled bank
//                    (Yamaha data; reference use only, never ship it).
//   --patch N        six-op only: play voice N (0..31) of the bank on every
//                    harmonics setting (fills all 32 slots with it). nekomata's
//                    model plays one voice and maps harmonics to velocity, so
//                    to reference it use --patch N and set velocity via --accent.
//   --decay F --lpg-colour F   voice mode only (default 0.5 / 0.5)
//   --seed N         seed stmlib::Random before Init (default 0x21 = stmlib's own
//                    initial state). The RNG is a process-global LCG shared by
//                    every engine; one engine per process keeps it reproducible.
//   --list           print engine table: index, name, sizeof, shared-buffer bytes
//   --info           same as --list (alias)
//   -o FILE          output file (raw f32 LE, stereo interleaved out,aux)

#include <cmath>
#include <cstdio>
#include <cstdlib>
#include <cstring>
#include <string>
#include <vector>

#include "plaits/dsp/dsp.h"
#include "plaits/dsp/voice.h"
#include "plaits/resources.h"
#include "stmlib/utils/buffer_allocator.h"
#include "stmlib/utils/random.h"

using namespace plaits;

static char shared_buffer[16384];

struct EngineInfo {
  const char* name;
  size_t size;
  Engine* (*make)();
};

template <typename T> static Engine* Make() { return new T(); }

// Plaits firmware 1.2 order (plaits/dsp/voice.cc Voice::Init): the eight
// 2023 engines (bank "orange") come first, then the original 16.
static const EngineInfo kEngines[24] = {
  {"virtual_analog_vcf", sizeof(VirtualAnalogVCFEngine), Make<VirtualAnalogVCFEngine>},
  {"phase_distortion", sizeof(PhaseDistortionEngine), Make<PhaseDistortionEngine>},
  {"six_op_a", sizeof(SixOpEngine), Make<SixOpEngine>},
  {"six_op_b", sizeof(SixOpEngine), Make<SixOpEngine>},
  {"six_op_c", sizeof(SixOpEngine), Make<SixOpEngine>},
  {"wave_terrain", sizeof(WaveTerrainEngine), Make<WaveTerrainEngine>},
  {"string_machine", sizeof(StringMachineEngine), Make<StringMachineEngine>},
  {"chiptune", sizeof(ChiptuneEngine), Make<ChiptuneEngine>},
  {"virtual_analog", sizeof(VirtualAnalogEngine), Make<VirtualAnalogEngine>},
  {"waveshaping", sizeof(WaveshapingEngine), Make<WaveshapingEngine>},
  {"fm", sizeof(FMEngine), Make<FMEngine>},
  {"grain", sizeof(GrainEngine), Make<GrainEngine>},
  {"additive", sizeof(AdditiveEngine), Make<AdditiveEngine>},
  {"wavetable", sizeof(WavetableEngine), Make<WavetableEngine>},
  {"chord", sizeof(ChordEngine), Make<ChordEngine>},
  {"speech", sizeof(SpeechEngine), Make<SpeechEngine>},
  {"swarm", sizeof(SwarmEngine), Make<SwarmEngine>},
  {"noise", sizeof(NoiseEngine), Make<NoiseEngine>},
  {"particle", sizeof(ParticleEngine), Make<ParticleEngine>},
  {"string", sizeof(StringEngine), Make<StringEngine>},
  {"modal", sizeof(ModalEngine), Make<ModalEngine>},
  {"bass_drum", sizeof(BassDrumEngine), Make<BassDrumEngine>},
  {"snare_drum", sizeof(SnareDrumEngine), Make<SnareDrumEngine>},
  {"hi_hat", sizeof(HiHatEngine), Make<HiHatEngine>},
};

static void Die(const char* msg) {
  fprintf(stderr, "plaits-ref: %s\n", msg);
  exit(1);
}

static std::vector<uint8_t> LoadSyx(const char* path) {
  FILE* f = fopen(path, "rb");
  if (!f) Die("cannot open --syx file");
  std::vector<uint8_t> d;
  int c;
  while ((c = fgetc(f)) != EOF) d.push_back(uint8_t(c));
  fclose(f);
  if (d.size() == 4104 && d[0] == 0xF0) {
    return std::vector<uint8_t>(d.begin() + 6, d.begin() + 6 + 4096);
  }
  if (d.size() == 4096) return d;
  Die("--syx must be a 4104-byte DX7 32-voice bulk dump or a raw 4096-byte bank");
  return d;
}

int main(int argc, char** argv) {
  int model = 8;
  std::string mode = "engine";
  float note = 48.0f, harmonics = 0.5f, timbre = 0.5f, morph = 0.5f;
  float accent = 0.8f, decay = 0.5f, lpg_colour = 0.5f;
  std::string trigger = "none";
  float gate_on_ms = 0.0f, gate_off_ms = 100.0f, ms = 500.0f;
  int block = kBlockSize;
  const char* out_path = NULL;
  const char* syx_path = NULL;
  bool list = false;
  uint32_t seed = 0x21;
  int patch_index = -1;

  for (int i = 1; i < argc; ++i) {
    std::string a = argv[i];
    auto next = [&]() -> const char* {
      if (i + 1 >= argc) Die(("missing value for " + a).c_str());
      return argv[++i];
    };
    if (a == "--model") model = atoi(next());
    else if (a == "--mode") mode = next();
    else if (a == "--note") note = atof(next());
    else if (a == "--harmonics") harmonics = atof(next());
    else if (a == "--timbre") timbre = atof(next());
    else if (a == "--morph") morph = atof(next());
    else if (a == "--accent") accent = atof(next());
    else if (a == "--decay") decay = atof(next());
    else if (a == "--lpg-colour") lpg_colour = atof(next());
    else if (a == "--trigger") trigger = next();
    else if (a == "--gate-on-ms") gate_on_ms = atof(next());
    else if (a == "--gate-off-ms") gate_off_ms = atof(next());
    else if (a == "--ms") ms = atof(next());
    else if (a == "--block") block = atoi(next());
    else if (a == "--syx") syx_path = next();
    else if (a == "--patch") patch_index = atoi(next());
    else if (a == "--seed") seed = uint32_t(strtoul(next(), NULL, 0));
    else if (a == "-o") out_path = next();
    else if (a == "--list" || a == "--info") list = true;
    else Die(("unknown option " + a).c_str());
  }

  stmlib::BufferAllocator allocator;

  if (list) {
    printf("kSampleRate=%.2f kCorrectedSampleRate=%.2f kBlockSize=%zu\n",
           kSampleRate, kCorrectedSampleRate, kBlockSize);
    printf("sizeof(plaits::Voice)=%zu\n", sizeof(Voice));
    printf("%-3s %-20s %8s %12s\n", "idx", "engine", "sizeof", "shared_bytes");
    for (int i = 0; i < 24; ++i) {
      allocator.Init(shared_buffer, sizeof(shared_buffer));
      Engine* e = kEngines[i].make();
      e->Init(&allocator);
      printf("%-3d %-20s %8zu %12zu\n", i, kEngines[i].name, kEngines[i].size,
             sizeof(shared_buffer) - allocator.free());
      delete e;
    }
    return 0;
  }

  if (!out_path) Die("missing -o FILE");
  if (model < 0 || model > 23) Die("--model must be 0..23");
  if (block < 1 || block > int(kMaxBlockSize)) Die("--block must be 1..24");

  std::vector<uint8_t> syx;
  if (syx_path) syx = LoadSyx(syx_path);

  const size_t total = size_t(ms * 1e-3f * kSampleRate);
  const size_t gate_on = size_t(gate_on_ms * 1e-3f * kSampleRate);
  const size_t gate_off = size_t(gate_off_ms * 1e-3f * kSampleRate);
  const bool gated = trigger == "gate";
  if (!gated && trigger != "none") Die("--trigger must be none or gate");

  std::vector<float> interleaved;
  interleaved.reserve(total * 2);

  stmlib::Random::Seed(seed);
  allocator.Init(shared_buffer, sizeof(shared_buffer));

  if (mode == "engine") {
    Engine* e = kEngines[model].make();
    e->Init(&allocator);
    const uint8_t* user = NULL;
    if (model >= 2 && model <= 4) {
      user = syx_path ? syx.data() : fm_patches_table[model - 2];
      if (patch_index >= 0) {
        if (patch_index > 31) Die("--patch must be 0..31");
        static uint8_t one_voice_bank[4096];
        for (int i = 0; i < 32; ++i) {
          memcpy(one_voice_bank + i * 128, user + patch_index * 128, 128);
        }
        user = one_voice_bank;
      }
    }
    e->LoadUserData(user);
    e->Reset();
    float out[kMaxBlockSize], aux[kMaxBlockSize];
    bool prev_high = false;
    for (size_t pos = 0; pos < total; pos += block) {
      size_t n = std::min(size_t(block), total - pos);
      EngineParameters p;
      bool high = gated && pos >= gate_on && pos < gate_off;
      if (gated) {
        p.trigger = (high && !prev_high ? TRIGGER_RISING_EDGE : TRIGGER_LOW) |
                    (high ? TRIGGER_HIGH : TRIGGER_LOW);
      } else {
        p.trigger = TRIGGER_UNPATCHED;
      }
      prev_high = high;
      p.note = note;
      p.harmonics = harmonics;
      p.timbre = timbre;
      p.morph = morph;
      p.accent = accent;
      bool already_enveloped = e->post_processing_settings.already_enveloped;
      e->Render(p, out, aux, n, &already_enveloped);
      for (size_t i = 0; i < n; ++i) {
        interleaved.push_back(out[i]);
        interleaved.push_back(aux[i]);
      }
    }
    delete e;
  } else if (mode == "voice") {
    if (syx_path) Die("--syx is engine mode only (Voice reads Plaits' banks)");
    Voice* v = new Voice();
    v->Init(&allocator);
    Patch patch;
    memset(&patch, 0, sizeof(patch));
    patch.note = note;
    patch.harmonics = harmonics;
    patch.timbre = timbre;
    patch.morph = morph;
    patch.engine = model;
    patch.decay = decay;
    patch.lpg_colour = lpg_colour;
    Modulations m;
    memset(&m, 0, sizeof(m));
    m.trigger_patched = gated;
    Voice::Frame frames[kMaxBlockSize];
    for (size_t pos = 0; pos < total; pos += block) {
      size_t n = std::min(size_t(block), total - pos);
      bool high = gated && pos >= gate_on && pos < gate_off;
      m.trigger = high ? 1.0f : 0.0f;
      v->Render(patch, m, frames, n);
      for (size_t i = 0; i < n; ++i) {
        interleaved.push_back(frames[i].out / 32768.0f);
        interleaved.push_back(frames[i].aux / 32768.0f);
      }
    }
    delete v;
  } else {
    Die("--mode must be engine or voice");
  }

  FILE* f = fopen(out_path, "wb");
  if (!f) Die("cannot open output");
  fwrite(interleaved.data(), sizeof(float), interleaved.size(), f);
  fclose(f);
  fprintf(stderr, "plaits-ref: %s model %d (%s), %zu frames -> %s\n",
          mode.c_str(), model, kEngines[model].name, total, out_path);
  return 0;
}
