# P7 (role-play turn) response fixtures

Hand-written answers to the turn prompt of `docs/PUBLIK-INTEGRATION.md` §6.9. Each `.json` file is
the JSON the model replies with; the tests send it as the reply text and charge it 4,900 micros,
the average of §8. They are for the Spanish `cafe` scenario at A1 (turn cap 12, goals `greet`,
`order_drink`, `order_food`, `ask_price`, `pay_leave`), and the first learner turn is "Hola,
buenos días. Quiero una café con leche.".

| File | For | What it shows |
|---|---|---|
| `valid.json` | the first turn | the §6.9 example answer: a 9-word Spanish reply, its English, a correction of "una café", goals `greet` and `order_drink` |
| `stream.json` | the first turn | the same answer as server-sent chunks, split mid-word (`le` / `che`), mid-escape (`\u00` / `e9`) and inside the correction; the last `reply` is the full reply |
| `R1-cut-off.txt` | R1 | a reply that ends in the middle of the object: it is not JSON |
| `R2-english-reply.json` | R2 | a reply of ten words in English |
| `R3-too-long.json` | R3 | a Spanish reply of 49 words, over the 40 an A1 reply may have |
| `R4-goals.json` | R4 | `goals_done` `["order_drink", "dance"]`: `dance` is not a goal of the scenario |
| `R5-correction-not-said.json` | R5 | a correction of "una leche", which the learner did not write |
| `new-word.json` | new words | a reply with "cruasán", in no course lemma and no learner word, beside "café" and "leche", which are |
| `end.json` | `end` | a closing reply with `end` true and every goal done |
