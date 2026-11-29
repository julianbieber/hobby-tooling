# hresearch

| Field        | Value                                                        |
| ------------ | ------------------------------------------------------------ |
| Type         | CLI + library (Rust)                                         |
| Binary       | `hresearch`                                                  |
| Owner        | @julianbieber                                                |
| Dependencies | `rusqlite` (bundled SQLite), `ureq`                          |
| Status       | experimental                                                 |

## Description

The tool `/research` writes a task's research files with — fetch and pin sources,
render a question's answer and refuse what is not backed by them — and the index
every project's research files are searched through. The format, the commands and
the index are documented in [`skills/research/README.md`](../../skills/research/README.md).

The library is what `hlib` and `hobby-research-lsp` read the index through, so the
index has one definition: `index::SCHEMA_VERSION` and the tables beside it.

## Install

```
just install-hresearch   # cargo install, from the repo root
```

## Test

```
cd tools/hresearch && just test
```
