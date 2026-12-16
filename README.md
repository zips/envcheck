# envcheck

[![CI](https://github.com/zips/envcheck/actions/workflows/ci.yml/badge.svg)](https://github.com/zips/envcheck/actions/workflows/ci.yml)

Check a `.env` file against `.env.example` before a deploy fails because of a missing variable.

Someone adds a setting, updates `.env.example`, and forgets to tell anyone. The app starts, then breaks the first time that setting is read. envcheck compares the two files and lists what is missing, empty, duplicated or unexpected. Rust, no dependencies, one small binary.

It prints variable **names only**. Values are never shown, so the output is safe to paste into a ticket or a CI log.

```console
$ envcheck
Missing from .env (listed in .env.example):
  MAIL_FROM
Present in .env but empty:
  SECRET_KEY
Defined more than once in .env:
  PORT
In .env but not in .env.example (not an error; add them to the example):
  DEBUG
```

## Install

```bash
cargo install --git https://github.com/zips/envcheck
```

## Use

```bash
envcheck                                         # compares .env with .env.example
envcheck --env .env.production                   # check a different file
envcheck --env deploy/.env --example .env.example
envcheck --strict                                # also fail on variables the example does not list
```

| Exit code | Meaning |
| --- | --- |
| 0 | The files agree |
| 1 | Something needs fixing |
| 2 | A file could not be read, or the arguments were wrong |

Run it in CI, in a pre-deploy step or in a Git hook.

## What it reports

| Finding | Fails the check |
| --- | --- |
| A variable in the example is missing | yes |
| A variable the example lists is present but empty | yes |
| A variable is defined more than once | yes |
| A line that is not `KEY=value`, with its line number | yes |
| A variable that is not in the example | only with `--strict` |

A variable left empty in `.env.example` is still required: the example says which names must exist, not what the values are.

## Format it reads

- `KEY=value`, with or without spaces around `=`
- `export KEY=value`
- Blank lines and `#` comments
- Single and double quoted values, including `#` inside quotes

## Limits

- It does not expand `${OTHER}` references or read multi-line values.
- An unquoted value that starts with `#` is read as a comment, so it counts as empty. Quote it.
- It checks that variables exist and are not empty. It does not check that values are valid.

## Develop

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

MIT licensed.
