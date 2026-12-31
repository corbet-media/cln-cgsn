# Typical mistakes with notifications

Handed to a fresh blind critic only (`cgs` `docs/LAYOUT.md`). Every entry reports what goes wrong, how to spot it, and what to do.

## 1. Bare codes and missing next steps
- **what goes wrong**: An action or warning notification reports a bare error code (`403`, `bad request`, `failed`) or repeats the status label without saying what broke or what the person or model should do next (`cdst/guide.md`, `wegoplace/tools/refusals.mjs`).
- **how to spot it**: Read `title`, `body`, and `action` without knowing internal source code; check whether a receiver can tell *what happened* and *what is accepted or next*.
- **what to do**: State what happened in plain words, name the accepted format, wait, or concrete next command/action, and keep security-gate notices non-disclosing where required.

## 2. False failure claims on dropped connections
- **what goes wrong**: A notification claims an action failed or aborted when a network call or stream merely dropped and the remote state is unconfirmed (`cdst/guide.md`, `fleet/web/copy.js`).
- **how to spot it**: Compare `facts` and `topic` against `body`: flag definitive failure verbs (`"failed"`, `"rejected"`, `"lost"`) when the brief only states a timeout, drop, or unknown state.
- **what to do**: State clearly that the connection dropped or outcome is unconfirmed, and say how to verify or safely repeat with the same id.

## 3. Intrusive noise for quiet background states
- **what goes wrong**: Routine or silent background events (such as minor version ticks or normal idle checks) emit urgent alerts, filler greetings (`"Hello! Just letting you know..."`), or multi-paragraph reports when the recipient only needs a short actionable signal (`wegoplace/AGENTS.md`).
- **how to spot it**: Check `severity` against `title` and `body` length; flag hype, exclamation spam, greetings, sign-offs, or report-length prose when the recipient asked for a scannable alert.
- **what to do**: Lead with the concrete state change or blockage in the title, keep the body to essential facts and next steps, and end once the facts are stated.

## 4. Machine notices missing structured facts
- **what goes wrong**: A notification addressed to a higher-up model (`recipient = "model"`, such as a coordinating agent) buries identifiers, counts, or blocking reasons inside conversational prose while omitting structured fields (`data`, `facts`, `action`).
- **how to spot it**: Inspect `recipient = "model"` outputs for missing `facts`/`data` keys or vague prose where the brief supplied concrete ids, states, or counts.
- **what to do**: Preserve every concrete identifier, state, and count from the brief verbatim in `facts`/`data` and keep `body` and `action` unambiguous.

## 5. Invented numbers, paths, or unconfirmed claims
- **what goes wrong**: The model invents timestamps, percentages, retry counts, file paths, or certainty not present in the brief or inputs (`cdst/guide.md`, `wegoplace/guides`).
- **how to spot it**: Cross-check every number, path, URL, and certainty claim in `title`, `body`, `action`, and `data` against the brief `facts`, `topic`, and `inputs`.
- **what to do**: Keep only facts present in the order and inputs; mark unconfirmed values explicitly as unknown or unconfirmed.

## 6. Overriding verbatim person words with derived fields
- **what goes wrong**: The notification obeys a derived `cds` setting even where `order.words` or `works/<name>/notes.md` stated something specific (`cgs` `docs/CONCEPT.md`).
- **how to spot it**: Compare the message against `person_words` verbatim; verify every requirement the person stated in their own words is honoured.
- **what to do**: Keep the person's verbatim words first wherever a derived field and the words disagree.
