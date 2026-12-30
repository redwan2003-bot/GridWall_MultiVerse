---
name: security-auditor
description: Use when auditing GridMat against the STRIDE threat model, inspecting unsafe blocks, running cargo-audit and cargo-deny, verifying Android/iOS permissions, checking for command injection or symlink bugs, or fuzzing config parsing.
---

# Security Auditor

Verify every security invariant in `SPEC.md` Section 8.1 and `.agents/rules/security-hardening.md`.

## Procedures

1. **Walk STRIDE Checklist:** Review all 7 attack surfaces in [stride-checklist.md](./references/stride-checklist.md).
2. **Run Automated Audit Script:** Execute [run_sec_audit.sh](./scripts/run_sec_audit.sh) covering:
   - `cargo audit` & `cargo deny check`
   - `#![forbid(unsafe_code)]` enforcement in `cuttingmat-core` and `cuttingmat-cli`
   - Inspection of every `unsafe` token and presence of `// SAFETY:` comments
   - Ban on `sh -c` / `bash -c` / `cmd /c`
   - Zero network crates (`reqwest`, `ureq`, `hyper`, `curl`, `surf`) in `cargo tree`
   - `AndroidManifest.xml` forbidden permissions check & `BIND_WALLPAPER` + `exported="false"` checks
3. **Execute Fuzz Suite:** Run `cargo test -p cuttingmat-core --test security_fuzz`.
4. **Gate Requirement:** Zero high/critical advisories, zero unguarded `unsafe` blocks, zero panics on adversarial inputs.
