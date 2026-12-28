# Factory words

48 words for the speech model, each in a male (`_m`) and a female (`_f`)
voice. The engine embeds these files, and the instrument editor copies them
into a project (ADR 0022).

**Where they come from.** The voices are `am_michael` and `af_heart` of
[Kokoro-82M](https://huggingface.co/hexgrad/Kokoro-82M), a text-to-speech
model by hexgrad. Its weights and voices are under the Apache License 2.0, and
its authors state that it was trained only on permissive or non-copyrighted
audio. No recording of a person was made for nekomata.

**How to change them.** Don't edit a file: change the word's line in
`scripts/gen_factory_words.py` and run `just factory-words <word>`, then
listen to it. A new word also goes in the `Words` list of `../main.lua` and in
the manual.
