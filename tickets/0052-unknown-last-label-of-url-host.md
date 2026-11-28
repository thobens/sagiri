---
id: "0052"
title: Replace the last label of a URL host that is no known suffix
status: todo
depends_on: ["0071"]
---

# 0052 — Replace the last label of a URL host that is no known suffix

## Why

The leakage budget keeps the public or internal suffix of a hostname. For the host of a
URL the code keeps more: `suffix_of` (`hostname.rs`) falls back to the last label when the
public suffix list does not know it, so that label is always kept.

Found by the security review at commit `5feb6b7` (finding 12, medium; guarantee G4):

```
changed  | http://payments.acme-prod:8080/health
      -> | http://irupopar.acme-prod:8080/health
changed  | http://db01.acme/x
      -> | http://bu89.acme/x
changed  | http://jenkins.office.acme/job/1
      -> | http://agivapi.molivu.acme/job/1
```

`service.namespace` is the normal form of a URL inside a Kubernetes cluster, and an
internal top-level name is often the company's name. Ticket 0006 chose this on purpose
(step 3 of its mapping); the review found that it gives away the most telling label.

**This ticket changes replacements for existing keys.** It may only be merged under the
new scheme label that ticket 0071 introduces.

## Scope

### `crates/sagiri-core/src/rules/hostname.rs`

- Under the new scheme label, `pseudonymize` keeps a suffix only if it is a known entry
  of the public suffix list, one of `INTERNAL_SUFFIXES`, or `home.arpa`. Otherwise the
  name has no kept suffix and every label is replaced, the last one included.
- Under `sagiri/v1` nothing changes.

### `.claude/skills/sagiri-security-review/references/guarantees.md`

- The hostname row needs no change: it already lists public and internal suffixes only.

## Out of scope

- A configurable list of internal suffixes.
- Detection of bare names without a known suffix.

## Design notes

- **Labels left of the old suffix keep their seed** (the label and everything to its
  right, in the original), so only the last label gets a new replacement, and the others
  change only because the scheme label does.
- **Golden vectors of `sagiri/v1` are unchanged.** The new label gets vectors of its own.

## Acceptance criteria

- [ ] Under the new label, the output for `http://payments.acme-prod:8080/health`
      contains neither `payments` nor `acme-prod`, keeps `:8080/health`, and the host has
      the shape of the original.
- [ ] Under the new label, `http://www.acme.co.uk/` still ends in `.co.uk` and
      `http://db01.corp/` in `.corp`.
- [ ] Under `sagiri/v1`, every golden vector passes unchanged.
- [ ] New golden vectors for the three lines above under the new label.
- [ ] `scripts/check.sh` passes.
