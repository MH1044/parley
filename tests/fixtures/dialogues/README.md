# Dialogue fixtures (module 23)

Hand-written for the tests, dedicated to the public domain (CC0). They sit over the Spanish seed
course in `tests/fixtures/seed-course/es/` and are read by
`crates/parley-core/tests/m23_two_voice_dialogues.rs`.

| File | Intended outcome |
| --- | --- |
| `valid-es.yaml` | Two dialogues (units 1 and 2); passes every rule. Unit 1 is `unreviewed`, unit 2 `reviewed`. |
| `bad-DL01.yaml` | An unknown field (`mood`): the schema refuses the file. |
| `bad-DL02.yaml` | `lang: fr` over the Spanish syllabus. |
| `bad-DL03.yaml` | Unit 2's dialogue names `es.a1.u09`, which the syllabus does not have (and unit 2 then has none). |
| `bad-DL04.yaml` | Only unit 1 has a dialogue. |
| `bad-DL05.yaml` | The partner of unit 1 is not a name of the syllabus. |
| `bad-DL06.yaml` | Line 2 has one wrong line, not two. |
| `bad-DL07.yaml` | A wrong line uses `perro`, which unit 1 does not teach. |
| `bad-DL08.yaml` | Line 4 has two options that are the same line. |
| `bad-DL09.yaml` | Every English text of unit 1 is Spanish. |
