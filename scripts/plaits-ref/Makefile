# plaits-ref: host build of Plaits (firmware 1.2 sources) for reference recordings.
#
#   make            -> ./plaits-ref     a0 and the six-op rate use exactly 48000 Hz
#   make hw         -> ./plaits-ref-hw  pristine Plaits: tuned for the hardware's
#                                       47872.34 Hz frame clock (kCorrectedSampleRate)
#
# Why two: plaits/dsp/dsp.h sets kSampleRate = 48000 but derives a0 (pitch
# reference) and the six-op engine's rate from kCorrectedSampleRate =
# 47872.34. Run at a true 48 kHz, pristine Plaits plays ~4.6 cents sharp.
# The default build overrides dsp.h (build/override48k/plaits/dsp/dsp.h comes
# first on the include path) so kCorrectedSampleRate = 48000.

# A pichenettes/eurorack checkout with its stmlib submodule. The fixtures in
# tests/fixtures/plaits/ were recorded from eurorack f4cfa76 (stmlib e3bd7c9).
EURORACK ?= ../eurorack
CXX      ?= g++
# -DTEST selects Plaits' host code paths (no ARM asm in stmlib/dsp/dsp.h, mock
# flash in user_data.h; it calls printf without <cstdio>, hence -include
# cstdio). -ffp-contract=off keeps a*b+c unfused, as Rust does.
CXXFLAGS ?= -O2 -g -std=c++11 -msse2 -ffp-contract=off -DTEST -include cstdio \
            -Wno-unused-variable -Wno-unused-local-typedefs -Wno-class-memaccess

SRCS = \
  plaits/dsp/voice.cc plaits/resources.cc \
  plaits/dsp/chords/chord_bank.cc \
  plaits/dsp/engine/additive_engine.cc plaits/dsp/engine/bass_drum_engine.cc \
  plaits/dsp/engine/chord_engine.cc plaits/dsp/engine/fm_engine.cc \
  plaits/dsp/engine/grain_engine.cc plaits/dsp/engine/hi_hat_engine.cc \
  plaits/dsp/engine/modal_engine.cc plaits/dsp/engine/noise_engine.cc \
  plaits/dsp/engine/particle_engine.cc plaits/dsp/engine/snare_drum_engine.cc \
  plaits/dsp/engine/speech_engine.cc plaits/dsp/engine/string_engine.cc \
  plaits/dsp/engine/swarm_engine.cc plaits/dsp/engine/virtual_analog_engine.cc \
  plaits/dsp/engine/waveshaping_engine.cc plaits/dsp/engine/wavetable_engine.cc \
  plaits/dsp/engine2/chiptune_engine.cc plaits/dsp/engine2/phase_distortion_engine.cc \
  plaits/dsp/engine2/six_op_engine.cc plaits/dsp/engine2/string_machine_engine.cc \
  plaits/dsp/engine2/virtual_analog_vcf_engine.cc plaits/dsp/engine2/wave_terrain_engine.cc \
  plaits/dsp/fm/algorithms.cc plaits/dsp/fm/dx_units.cc \
  plaits/dsp/physical_modelling/modal_voice.cc plaits/dsp/physical_modelling/resonator.cc \
  plaits/dsp/physical_modelling/string.cc plaits/dsp/physical_modelling/string_voice.cc \
  plaits/dsp/speech/lpc_speech_synth.cc plaits/dsp/speech/lpc_speech_synth_controller.cc \
  plaits/dsp/speech/lpc_speech_synth_phonemes.cc plaits/dsp/speech/lpc_speech_synth_words.cc \
  plaits/dsp/speech/naive_speech_synth.cc plaits/dsp/speech/sam_speech_synth.cc \
  stmlib/dsp/units.cc stmlib/utils/random.cc

OBJS_48K = $(patsubst %.cc,build/48k/%.o,$(SRCS)) build/48k/main.o
OBJS_HW  = $(patsubst %.cc,build/hw/%.o,$(SRCS)) build/hw/main.o
OVERRIDE = build/override48k/plaits/dsp/dsp.h

all: plaits-ref
hw: plaits-ref-hw

$(OVERRIDE): $(EURORACK)/plaits/dsp/dsp.h
	@mkdir -p $(dir $@)
	sed 's/kCorrectedSampleRate = 47872.34f/kCorrectedSampleRate = 48000.0f/' $< > $@
	grep -q 'kCorrectedSampleRate = 48000.0f' $@

build/48k/%.o: $(EURORACK)/%.cc $(OVERRIDE)
	@mkdir -p $(dir $@)
	$(CXX) $(CXXFLAGS) -Ibuild/override48k -I$(EURORACK) -c $< -o $@

build/48k/main.o: main.cpp $(OVERRIDE)
	@mkdir -p $(dir $@)
	$(CXX) $(CXXFLAGS) -Ibuild/override48k -I$(EURORACK) -c $< -o $@

build/hw/%.o: $(EURORACK)/%.cc
	@mkdir -p $(dir $@)
	$(CXX) $(CXXFLAGS) -I$(EURORACK) -c $< -o $@

build/hw/main.o: main.cpp
	@mkdir -p $(dir $@)
	$(CXX) $(CXXFLAGS) -I$(EURORACK) -c $< -o $@

plaits-ref: $(OBJS_48K)
	$(CXX) -o $@ $^ -lm

plaits-ref-hw: $(OBJS_HW)
	$(CXX) -o $@ $^ -lm

clean:
	rm -rf build plaits-ref plaits-ref-hw

.PHONY: all hw clean
