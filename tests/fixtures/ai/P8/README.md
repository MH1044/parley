# P8 (role-play summary) response fixtures

Hand-written answers to the summary prompt of `docs/PUBLIK-INTEGRATION.md` §6.10. Each file is the
JSON the model replies with. They answer the conversation of the module 11 tests: the Spanish
`cafe` scenario, three learner lines, "Hola, buenos días. Quiero una café con leche.", "Quiero un
pan tostado, por favor." and "¿Cuánto es? Gracias, adiós.". The tests charge each reply 3,000
micros.

| File | Rule | What it shows |
|---|---|---|
| `valid.json` | M1 to M5 pass | a 17-word summary, two mistakes that occur in the learner's lines, three new items (two phrases and one word) |
| `M2-nine-items.json` | M2 | nine items: the whole answer is refused |
| `M3-61-words.json` | M3 | a summary of 61 words: the whole answer is refused |
| `M4-duplicate-items.json` | M4 | the first item is an item of the course ("La cuenta, por favor."), and the third equals the second once normalised: only those two are dropped |
| `M5-unknown-mistake.json` | M5 | the second mistake's words are in no learner line: only that mistake is dropped |
