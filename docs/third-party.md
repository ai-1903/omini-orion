# Third-Party Upstream Repositories

`third_party/` is a git-ignored staging folder for upstream open-source projects that are
evaluated or integrated into Omini ORION. Clones live only on the local machine — they are
never tracked as nested Git repositories inside this repository.

Clones are made shallow (`git clone --depth 1`) to keep disk usage low.

## Current repositories

| Repository | Role | Upstream | License |
| --- | --- | --- | --- |
| `third_party/Motrix` | Download manager (Aria2-based) — reference for Omini's download app | <https://github.com/agalwood/Motrix.git> | MIT |
| `third_party/localsend` | LAN file transfer — reference for Omini's file-sharing app | <https://github.com/localsend/localsend> | Apache-2.0 |
| `third_party/Hermes` | Browser-side network toolbox (online test, Whois/RDAP, security assessment, color conversion, hashing) — Docker-deployed PHP tool site, reference for privacy-first local tooling | <https://github.com/ai-1903/Hermes.git> | Unspecified |

## Adding a repository

1. `git clone --depth 1 <upstream-url> third_party/<name>` — no `.gitignore` change is
   needed; the whole folder is ignored.
2. Add a row to the table above.
