#!/usr/bin/env python3
"""Rewrite-progress dashboard for lost-heaven-reborn.

Reads the frozen docs/progress.json ledger (never writes it) plus the
hand-maintained docs/rewrite-overlay.json of post-snapshot ports, and
regenerates the Rewrite progress README fragment plus per-binary SVG cards
under docs/rewrite/.

Definitions mirror the mafia-re progress section honestly adapted to a Rust
behavioral rewrite: cards count each binary's own functions without the C
runtime. Implemented means reviewed Rust source with tests. Verified means
original-data or instruction-level differential evidence on top. There is no
reccmp score here; byte-exact C++ matching does not apply to Rust ports.

Usage:
  python3 scripts/rewrite_progress.py --write   # regenerate fragment + SVGs
  python3 scripts/rewrite_progress.py --check   # verify without writes
"""
from functools import lru_cache
import json
import re
import runpy
import sys
from pathlib import Path
from xml.sax.saxutils import escape

ROOT = Path(__file__).resolve().parent.parent
LEDGER = ROOT / "docs" / "progress.json"
OVERLAY = ROOT / "docs" / "rewrite-overlay.json"
README = ROOT / "README.md"
SVG_DIR = ROOT / "docs" / "rewrite"
START = "<!-- rewrite-progress:start -->"
END = "<!-- rewrite-progress:end -->"

BINARY_ORDER = ["Game.exe", "LS3DF.dll", "rw_data.dll", "Setup.exe (supplied configuration)"]
BINARY_ROLE = {
    "Game.exe": "Game and mission executable",
    "LS3DF.dll": "3D, animation, audio and rendering engine",
    "rw_data.dll": "Game archive and data access library",
    "Setup.exe (supplied configuration)": "Installed game configuration utility",
}
RVA_RE = re.compile(r"^0x[0-9a-f]+$")
# Symbols that declare themselves unimplemented by name.
STUB_NAME_RE = re.compile(r"_(?:unsupported|unavailable|stub)$")

# rw_data.dll own-function evidence (CRT excluded).
# Denominator source: mafia-re tools/progress.py Target("rw_data.dll",
# "RWDATA", 62): functions from the start of .text up to the first import
# thunk or CRT function; first CRT = RVA 0x5cc0 (operator delete
# ??3@YAXPAX@Z, library_msvc.h:7). The own set is 58 retained-pseudocode
# RVAs plus 4 XCU thunks: 12 retained init/synthetic (0x1010-0x1160),
# 26 named FUNCTION (rw_data.cpp + rw_data.h:26), 4
# scalar-deleting dtors / S_HANDLE assign (rw_data.h:38,
# rw_data_inter.h:149,152,220), 16 STL TEMPLATE instantiations
# (rw_data_inter.h:260-315), plus 4 XCU startup thunks (0x1000, 0x1060,
# 0x10f0, 0x1130) proven by the live .CRT$XCU slots at 0x1000c004-0x1000c010
# (NULL __xc_a at 0x1000c000, NULL terminator at 0x1000c014; bounds call passes
# 0x1000c000-0x1000c014) holding [0x10001000, 0x10001060, 0x100010f0,
# 0x10001130], and
# raw-body decode (each: CALL ctor + JMP $E-register; e.g. 0x1000 calls
# 0x1010, jumps 0x1030). Those 4 carry no retained pseudocode (Ghidra folds
# the boundaries) but are address-evidenced from the shipped bytes, so the
# Binja-only gap is zero and the own set is fully closed at 62.
RW_DATA_SHA256 = "67f72c30cc7fe941f5526b8602a0bd2785baa0f22617bbcfd4a71bacd79b8d49"
RW_DATA_FIRST_CRT_RVA = 0x5CC0
RW_DATA_OWN_RVAS = frozenset({
    # init/synthetic (12)
    "0x1010", "0x1030", "0x1040", "0x1070", "0x1090", "0x10a0",
    "0x1100", "0x1110", "0x1120", "0x1140", "0x1150", "0x1160",
    # named own functions (26)
    "0x1170", "0x11e0", "0x1330", "0x13b0", "0x1640", "0x1820",
    "0x1850", "0x18a0", "0x1b90", "0x23e0", "0x25a0", "0x25c0",
    "0x3730", "0x3900", "0x39f0", "0x3f50", "0x4040", "0x4120",
    "0x4130", "0x4140", "0x4150", "0x4160", "0x4250", "0x4690",
    "0x4720", "0x5740",
    # scalar-deleting dtors / S_HANDLE assignment (4)
    "0x1340", "0x1360", "0x1380", "0x5750",
    # XCU startup thunks (4): CALL ctor + JMP $E, pointed to by the live
    # .CRT$XCU table; raw-byte evidenced, no retained pseudocode.
    "0x1000", "0x1060", "0x10f0", "0x1130",
    # STL templates (16)
    "0x4730", "0x4760", "0x4970", "0x4c90", "0x4ce0", "0x4ef0",
    "0x4f00", "0x4f30", "0x5230", "0x55c0", "0x5600", "0x5630",
    "0x5650", "0x59f0", "0x5a30", "0x5a50",
})
RW_DATA_BINJA_ONLY_GAP = 0
RW_DATA_OWN_TOTAL = len(RW_DATA_OWN_RVAS) + RW_DATA_BINJA_ONLY_GAP  # 62
# Per-binary own-function denominators (without CRT/external libs),
# sourced from audited mafia-re (2a0d9f5, --nolib).
GAME_SHA256 = "08398317c8dc423dbb3e559f0ba53c207a8eaf5bcefa915dff83b7a86416ab27"
LS3DF_SHA256 = "e211c85009440d6c032f2074d79184f074a9a046574648745c2594b4cef178a6"
SETUP_SHA256 = "c6abff923ecedafc26be3f1abdb8fe286f3a0be1e787ea7b659b6c01a077d25d"
OWN_TOTAL_BY_SHA = {
    GAME_SHA256: 4573,
    LS3DF_SHA256: 1361,
    RW_DATA_SHA256: RW_DATA_OWN_TOTAL,
    SETUP_SHA256: 17,
}
# Rust crate root per symbol prefix: rw_data ports live in lhr-assets, not
# lhr-engine.
CRATE_OF_SYMBOL_ROOT = {
    "lhr_engine": "lhr-engine",
    "lhr_assets": "lhr-assets",
    "lhr_math_native": "lhr-math-native",
    "lhr_decomp_parity": "lhr-decomp-parity",
    "lhr_script_vm": "lhr-script-vm",
    "lhr_ls3df": "lhr-ls3df",
    "lhr_ui_hud": "lhr-ui-hud",
}


def load_ledger():
    document = json.loads(LEDGER.read_text(encoding="utf-8"))
    libraries = {
        lib["name"]: lib for lib in document["function_progress"]["libraries"]
    }
    ports = document["function_progress"]["scoped_ports"]
    return libraries, ports


def load_overlay():
    return json.loads(OVERLAY.read_text(encoding="utf-8"))


def ledger_ports_by_binary(ports):
    """Map binary SHA-256 to {rva: differential} from the frozen ledger."""
    by_sha = {}
    for port in ports:
        differential = bool((port.get("comparison") or {}).get("id"))
        for function in port.get("functions", []):
            sha = function["binary_sha256"]
            rva = function["entry_rva"].lower()
            known = by_sha.setdefault(sha, {})
            known[rva] = known.get(rva, False) or differential
    return by_sha


def validate_overlay_metadata(overlay):
    """Check metadata shape, not the truth or completeness of its evidence."""
    if not isinstance(overlay, dict) or not isinstance(overlay.get("functions"), list):
        raise ValueError("overlay functions must be a list")
    symbol_path = re.compile(r"[A-Za-z_][A-Za-z0-9_]*(?:::[A-Za-z_][A-Za-z0-9_]*){2,}")
    for index, entry in enumerate(overlay["functions"]):
        if not isinstance(entry, dict):
            raise ValueError(f"overlay entry {index} must be an object")
        for field in ("binary", "rva", "tier", "symbol", "evidence"):
            value = entry.get(field)
            if not isinstance(value, str) or not value.strip():
                raise ValueError(f"overlay entry {index}: {field} must be a nonempty string")
        if not RVA_RE.fullmatch(entry["rva"].lower()):
            raise ValueError(f"bad RVA form: {entry['rva']}")
        if entry["tier"] not in ("differential", "contract"):
            raise ValueError(f"bad tier: {entry['tier']}")
        if not symbol_path.fullmatch(entry["symbol"]):
            raise ValueError(f"bad symbol path: {entry['symbol']}")
        if "construction_covered" in entry and not isinstance(entry["construction_covered"], bool):
            raise ValueError(f"overlay entry {index}: construction_covered must be a boolean")


@lru_cache(maxsize=1)
def _rust_lexer():
    # Load the existing standalone lexer by sibling path, including when this
    # script itself was loaded with importlib rather than run from scripts/.
    return runpy.run_path(str(Path(__file__).with_name("rust_boundaries.py")))


def _matching(stream, start, open_token, close_token):
    """Index of the token closing the group opened at `start`, or None."""
    depth = 0
    for index in range(start, len(stream)):
        if stream[index] == open_token:
            depth += 1
        elif stream[index] == close_token:
            depth -= 1
            if depth == 0:
                return index
    return None


def _is_bare_err_body(body):
    """True when a function body only returns `Err(..)`.

    `let _ = ..;` statements that silence unused parameters may precede it.
    """
    index = 0
    while body[index:index + 3] == ["let", "_", "="]:
        end = body.index(";", index) if ";" in body[index:] else None
        if end is None:
            return False
        index = end + 1
    if body[index:index + 2] != ["Err", "("]:
        return False
    return _matching(body, index + 1, "(", ")") == len(body) - 1


@lru_cache(maxsize=64)
def _function_index(source):
    """Token stream of `source` and the positions of each `fn NAME`."""
    lexer = _rust_lexer()
    try:
        stream = tuple(token for token, _ in lexer["tokens"](source))
    except lexer["AuditError"] as error:
        raise ValueError(f"cannot inspect function bodies: {error}") from error
    # Functions inside `#[cfg(test)] mod name { .. }` are test doubles; a
    # same-named mock must not hide (or stand in for) the production body.
    excluded = []
    test_attribute = ("#", "[", "cfg", "(", "test", ")", "]", "mod")
    for index in range(len(stream) - len(test_attribute)):
        if stream[index:index + len(test_attribute)] == test_attribute:
            start = index + len(test_attribute) + 1
            if start < len(stream) and stream[start] == "{":
                end = _matching(stream, start, "{", "}")
                excluded.append((start, len(stream) if end is None else end))
    functions = {}
    for index in range(len(stream) - 1):
        if stream[index] == "fn" and not any(a <= index <= b for a, b in excluded):
            functions.setdefault(stream[index + 1], []).append(index)
    return stream, functions


def stub_function_bodies(source, name):
    """Bare-`Err` classification of every `fn name` with a body in `source`.

    Returns None when the file defines no such function with a body (types,
    constants, trait declarations), else whether all of the bodies are stubs.
    Comments and literals are ignored by the shared lexer.
    """
    stream, functions = _function_index(source)
    bodies = []
    for index in functions.get(name, ()):
        cursor = index + 2
        if cursor < len(stream) and stream[cursor] == "<":
            depth = 0
            while cursor < len(stream):
                if stream[cursor] == "-" and stream[cursor + 1:cursor + 2] == (">",):
                    cursor += 2  # `->` inside a bound such as `F: Fn() -> u8`
                    continue
                depth += {"<": 1, ">": -1}.get(stream[cursor], 0)
                cursor += 1
                if depth == 0:
                    break
        if cursor >= len(stream) or stream[cursor] != "(":
            continue
        close = _matching(stream, cursor, "(", ")")
        if close is None:
            continue
        cursor = close + 1
        while cursor < len(stream) and stream[cursor] not in ("{", ";"):
            cursor += 1
        if cursor >= len(stream) or stream[cursor] == ";":
            continue
        end = _matching(stream, cursor, "{", "}")
        if end is None:
            continue
        bodies.append(list(stream[cursor + 1:end]))
    if not bodies:
        return None
    return all(_is_bare_err_body(body) for body in bodies)


def _qualifier_names(source):
    """Necessary lexical names only, not Rust scope/type/method resolution.

    Includes declarations and explicit import spellings; ignores comments and
    literals. cfg, macros, glob imports and the imported targets still need
    compiler/source review. A matching name does not prove a behavioral port.
    """
    lexer = _rust_lexer()
    try:
        stream = [token for token, _ in lexer["tokens"](source)]
    except lexer["AuditError"] as error:
        raise ValueError(f"cannot inspect symbol qualifiers: {error}") from error
    names = set()
    importing = False
    previous = None
    declarations = {"struct", "enum", "trait", "union", "type", "mod"}
    for token in stream:
        if token == "use":
            importing = True
        elif token == ";":
            importing = False
        if previous in declarations or importing:
            name = token.removeprefix("r#")
            if re.fullmatch(r"[A-Za-z_][A-Za-z0-9_]*", name):
                names.add(name)
        previous = token
    return names


def _glob_import_target_files(body, module_file, crate_src):
    """Module files pulled in by `use ...::*;` glob imports, resolved lexically.

    Only intra-crate targets (leading `super` chains or `crate`/`self`
    roots under the crate src dir). Anything else (extern crates,
    unresolved paths) is ignored: names from outside the audited tree
    must not silently satisfy a qualifier.
    """
    try:
        crate_root = crate_src.resolve()
        rel = module_file.resolve().relative_to(crate_root)
    except (OSError, ValueError):
        return []
    segments = list(rel.with_suffix("").parts)
    if segments and segments[-1] == "mod":
        segments.pop()
    targets = []
    for match in re.finditer(
        r"use\s+((?:super|crate|self)(?:::[A-Za-z_][A-Za-z0-9_]*)*)\s*::\s*\*\s*;",
        body,
    ):
        steps = match.group(1).split("::")
        if steps[0] in ("crate", "self"):
            current = []
            steps = steps[1:]
        else:
            current = list(segments)
            while steps and steps[0] == "super":
                if current:
                    current.pop()
                steps.pop(0)
        candidate_dir = crate_root.joinpath(*current, *steps)
        for candidate in (candidate_dir.with_suffix(".rs"), candidate_dir / "mod.rs"):
            try:
                resolved = candidate.resolve()
                resolved.relative_to(crate_root)
            except (OSError, ValueError):
                continue
            if resolved.is_file():
                targets.append(resolved)
                break
    return targets


def _glob_qualifier_names(body, module_file, crate_src, seen):
    """Qualifier names importable through intra-crate glob imports.

    A `use super::*;` makes the parent module's declared names lexically
    available exactly like a local declaration (e.g. a type declared in
    `rw_data.rs` and used in `rw_data/write.rs`). Only direct glob
    targets are consulted, never a whole-crate substring search.
    """
    try:
        key = module_file.resolve()
    except OSError:
        return set()
    if key in seen:
        return set()
    seen.add(key)
    names = set()
    for target in _glob_import_target_files(body, module_file, crate_src):
        if target in seen:
            continue
        try:
            text = target.read_text(encoding="utf-8")
        except OSError:
            continue
        names |= _qualifier_names(text)
        names |= _glob_qualifier_names(text, target, crate_src, seen)
    return names


def validate_overlay(overlay, libraries, ledger_ports):
    """Raise ValueError on any inconsistency a commit must not introduce."""
    # Reject malformed/empty evidence before reading source or producing cards.
    # A nonempty description still needs independent provenance/runtime review.
    validate_overlay_metadata(overlay)
    sha_of = {lib["name"]: lib["binary_sha256"] for lib in libraries.values()}
    seen = set()
    qualifier_cache = {}
    for entry in overlay["functions"]:
        name = entry["binary"]
        if name not in sha_of:
            raise ValueError(f"unknown binary: {name}")
        rva = entry["rva"].lower()
        if not RVA_RE.match(rva):
            raise ValueError(f"bad RVA form: {rva}")
        if entry["tier"] not in ("differential", "contract"):
            raise ValueError(f"bad tier: {entry['tier']}")
        key = (sha_of[name], rva)
        if key in seen:
            raise ValueError(f"duplicate overlay entry: {name} {rva}")
        seen.add(key)
        if rva in ledger_ports.get(sha_of[name], {}):
            raise ValueError(f"overlay duplicates ledger port: {name} {rva}")
        if sha_of[name] == RW_DATA_SHA256 and rva not in RW_DATA_OWN_RVAS:
            raise ValueError(f"rw_data overlay entry outside own set: {rva}")
        # Rust symbol must exist in the tree (last path component in its module).
        # Crates map to their kebab-case directories; nested modules resolve to
        # subpaths (e.g. lhr_assets::rw_data::write::X -> lhr-assets/src/rw_data/write.rs).
        parts = entry["symbol"].split("::")
        crate_dirs = CRATE_OF_SYMBOL_ROOT
        if parts[0] not in crate_dirs or len(parts) < 3:
            raise ValueError(f"bad symbol path: {entry['symbol']}")
        crate_dir = crate_dirs[parts[0]]
        # Method symbols carry type segments (e.g. Handles::dta_open_write);
        # resolve to the deepest existing module file under the leading path.
        # #[path]-aware fallback: when the direct module file exists but does
        # not define the trailing name, only consult files referenced by its
        # #[path = "..."] attributes (sibling submodules such as
        # texture_factory.rs / texture_surface.rs / texture_load_image.rs
        # behind itexture.rs). Whole-crate substring search is forbidden: it
        # would mask wrong-module symbol paths.
        try:
            lib_body = (ROOT / "crates" / crate_dir / "src" / "lib.rs").read_text(encoding="utf-8")
        except OSError:
            lib_body = ""
        found = None
        module_end = None
        for i in range(len(parts) - 1, 1, -1):
            candidate = ROOT / "crates" / crate_dir / "src" / ("/".join(parts[1:i]) + ".rs")
            if candidate.exists():
                # Module membership: an on-disk file is not a module unless
                # the crate root declares it (texture_factory.rs etc. live
                # behind itexture.rs via #[path], never as crate modules).
                if not re.search(r"\bmod\s+" + re.escape(parts[1]) + r"\b", lib_body):
                    continue
                found = candidate
                module_end = i
                break
        body = found.read_text(encoding="utf-8") if found is not None else ""
        unresolved = set()
        if found is not None and parts[module_end:-1]:
            if found not in qualifier_cache:
                qualifier_cache[found] = _qualifier_names(body) | _glob_qualifier_names(
                    body, found, ROOT / "crates" / crate_dir / "src", set()
                )
            unresolved = set(parts[module_end:-1]) - qualifier_cache[found]
        if found is None or unresolved or not re.search(r"\b" + re.escape(parts[-1]) + r"\b", body):
            path_targets = []
            if found is not None:
                try:
                    for m in re.finditer(r'#\[path\s*=\s*"([^"]+)"\]', body):
                        target = (found.parent / m.group(1)).resolve()
                        try:
                            target.relative_to((ROOT / "crates" / crate_dir / "src").resolve())
                        except ValueError:
                            continue
                        if target.is_file():
                            path_targets.append(target)
                except OSError:
                    path_targets = []
            for candidate in sorted(path_targets):
                # Preserve the existing path-sibling spelling convention, but
                # do not let a known final type hide another missing segment.
                if unresolved - {candidate.stem}:
                    continue
                try:
                    text = candidate.read_text(encoding="utf-8")
                except OSError:
                    continue
                if re.search(r"\b" + re.escape(parts[-1]) + r"\b", text):
                    # Penultimate-segment gate: the name before the symbol
                    # must be the defining file's stem (a real submodule
                    # like texture_surface), the re-exporting module itself
                    # (itexture, via `pub use factory::*`), or a type/trait
                    # defined in that module (TextureResources::method living
                    # in a #[path] sibling). Without this,
                    # itexture::bogus_mid::load_image would pass via
                    # texture_load_image.rs.
                    found_body = ""
                    if found is not None:
                        try:
                            found_body = found.read_text(encoding="utf-8")
                        except OSError:
                            found_body = ""
                    is_type_in_found = bool(
                        re.search(
                            r"(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|trait|union)\s+"
                            + re.escape(parts[-2])
                            + r"\b",
                            found_body,
                        )
                    )
                    if parts[-2] != candidate.stem and (
                        found is None
                        or (parts[-2] != found.stem and not is_type_in_found)
                    ):
                        continue
                    found = candidate
                    body = text
                    break
            else:
                found = None
        if found is None:
            if unresolved:
                raise ValueError(
                    f"unresolved symbol qualifiers {sorted(unresolved)}: {entry['symbol']}"
                )
            raise ValueError(
                f"missing module file: {ROOT / 'crates' / crate_dir / 'src' / (parts[1] + '.rs')}"
            )
        if entry.get("construction_covered"):
            # Covered-by-construction entries name a covering type/impl that
            # provides the semantics (Vec growth, construction, drop); they
            # must never claim differential tier (checked by test).
            if entry["tier"] == "differential":
                raise ValueError(f"construction-covered entry claims differential: {entry['symbol']}")
            if not re.search(r"\b" + re.escape(parts[-1]) + r"\b", body):
                raise ValueError(f"symbol not found: {entry['symbol']}")
        elif sha_of[name] == RW_DATA_SHA256 and re.search(
            r"(?:pub(?:\([^)]*\))?\s+)?(?:struct|enum|union|trait)\s+"
            + re.escape(parts[-1])
            + r"\b",
            body,
        ):
            raise ValueError(
                f"behavior symbol is a bare type, not behavior: {entry['symbol']}"
            )
        elif sha_of[name] == RW_DATA_SHA256 and not re.search(
            r"(?:pub(?:\([^)]*\))?\s+)?(?:fn|const|static)\s+"
            + re.escape(parts[-1])
            + r"\b",
            body,
        ):
            raise ValueError(f"behavior symbol is not defined code: {entry['symbol']}")
        elif not re.search(r"\b" + re.escape(parts[-1]) + r"\b", body):
            raise ValueError(f"symbol not found: {entry['symbol']}")
        # A function that only returns Err(..), or is named as unsupported, is
        # a stub, not a port. The flag must match both ways so a later real
        # port clears it.
        # Placeholders with other shapes (constant returns, empty bodies) may
        # be flagged when their evidence says STUB; they never must be.
        bare_err = bool(stub_function_bodies(body, parts[-1]))
        named = bool(STUB_NAME_RE.search(parts[-1]))
        required = bare_err or named
        allowed = required or "STUB" in entry["evidence"]
        flagged = bool(entry.get("stub", False))
        if required and not flagged:
            reason = "only returns Err(..)" if bare_err else "is named as unsupported"
            raise ValueError(
                f"stub flag mismatch (the function {reason}; set \"stub\": true): "
                f"{entry['symbol']}"
            )
        if flagged and not allowed:
            raise ValueError(
                f"stub flag mismatch (the function has a body and the evidence "
                f"does not say STUB; remove \"stub\"): {entry['symbol']}"
            )


def aggregate(libraries, ports, overlay):
    """Per-binary totals with ledger + overlay combined (overlay never edited)."""
    sha_of = {lib["name"]: lib["binary_sha256"] for lib in libraries.values()}
    ledger_ports = ledger_ports_by_binary(ports)
    cards = []
    for name in BINARY_ORDER:
        lib = libraries[name]
        sha = sha_of[name]
        inventory = set(e.lower() for e in lib.get("retained_entries", []))
        base = ledger_ports.get(sha, {})
        extra = [
            e for e in overlay["functions"]
            if e["binary"] == name
        ]
        ported = dict(base)
        covered = set()
        stubs = set()
        for entry in extra:
            rva = entry["rva"].lower()
            if entry.get("stub"):
                stubs.add(rva)
                continue
            ported[rva] = entry["tier"] == "differential"
            if entry.get("construction_covered"):
                covered.add(rva)
        if sha == RW_DATA_SHA256:
            # Never count CRT (or mistyped) entries toward an own-function card.
            ported = {
                rva: differential for rva, differential in ported.items()
                if rva in RW_DATA_OWN_RVAS
            }
            covered = {rva for rva in covered if rva in RW_DATA_OWN_RVAS}
        else:
            covered = set()
        behavior = {rva: diff for rva, diff in ported.items() if rva not in covered}
        inventoried = sum(1 for rva in ported if rva in inventory)
        cards.append({
            "name": name,
            "role": BINARY_ROLE[name],
            "total": OWN_TOTAL_BY_SHA.get(sha, lib.get("inventory_total", 0)),
            "ported": len(behavior),
            "covered": len(covered),
            "stubs": len(stubs),
            "verified": sum(1 for differential in behavior.values() if differential),
            "inventoried": inventoried,
            "estimate": False,
        })
    return cards


def render_svg(card):
    total = max(card["total"], 1)
    covered = card.get("covered", 0)
    pct = 100.0 * card["ported"] / total
    ported_w = min(560.0, 560.0 * card["ported"] / total)
    covered_w = min(560.0, 560.0 * (card["ported"] + covered) / total)
    verified_w = min(560.0, 560.0 * card["verified"] / total)
    estimate = " (estimate*)" if card["estimate"] else ""
    covered_text = f" + {covered} construction-covered" if covered else ""
    stubs = card.get("stubs", 0)
    stub_text = f" · {stubs} stubs excluded" if stubs else ""
    covered_rect = (
        f'\n<rect x="24" y="94" width="{covered_w:.1f}" height="18" rx="4" fill="#94a3b8"/>'
        if covered
        else ""
    )
    legend = (
        "own functions, no CRT · dark blue = verified · blue = ported · slate = construction-covered"
        if covered
        else "own functions, no CRT · dark blue = verified · blue = ported"
    )
    return f"""<svg xmlns="http://www.w3.org/2000/svg" width="640" height="148" role="img">
<rect width="640" height="148" rx="8" fill="#f6f8fa"/>
<text x="24" y="34" font-family="sans-serif" font-size="20" font-weight="bold" fill="#1f2328">{escape(card["name"])}</text>
<text x="24" y="56" font-family="sans-serif" font-size="13" fill="#59636e">{escape(card["role"])}</text>
<text x="24" y="82" font-family="sans-serif" font-size="14" fill="#1f2328">Implemented {card["ported"]}/{card['total']} ({pct:.1f}%){estimate}{covered_text} · Verified {card['verified']}{stub_text}</text>
<rect x="24" y="94" width="560" height="18" rx="4" fill="#d1d9e0"/>{covered_rect}
<rect x="24" y="94" width="{ported_w:.1f}" height="18" rx="4" fill="#60a5fa"/>
<rect x="24" y="94" width="{verified_w:.1f}" height="18" rx="4" fill="#2563eb"/>
<text x="24" y="132" font-family="sans-serif" font-size="11" fill="#59636e">{legend}</text>
</svg>
"""


def render_fragment(cards, overlay):
    lines = [
        "## Rewrite progress",
        "",
        '<p align="center">',
    ]
    for card in cards:
        slug = (
            card["name"]
            .lower()
            .replace(".dll", "")
            .replace(".exe", "")
            .replace(" (supplied configuration)", "")
            .replace(" ", "-")
        )
        lines.append(f'<img src="docs/rewrite/{slug}.svg" width="49%">')
    lines += [
        "</p>",
        "",
        "The cards count each binary's own functions, without the C runtime linked "
        "into it. *Implemented* is how many of them have reviewed Rust source with "
        "tests. *Stubs* are placeholders: functions that only return an error, "
        "are named `*_unsupported`/`*_unavailable`/`*_stub`, or whose evidence "
        "marks them STUB; they are listed for traceability and excluded from "
        "Implemented. "
        "*Verified* is how many implemented functions carry original-data or "
        "instruction-level differential evidence on top. There is no reccmp score "
        "here: byte-exact C++ matching does not apply to behavioral Rust ports. "
        "The function counts come from audited `mafia-re` (`2a0d9f5`, `--nolib`) "
        "own-function inventories (excluding CRT and external libraries). "
        "`rw_data.dll` additionally reports "
        "construction-covered CRT/startup/empty/synthetic helpers (no separate "
        "code; covering construction + transparent evidence, contract tier only) "
        "apart from behavior ports. Static pseudocode retention, scoped ports, "
        "tests and original-runtime comparisons are independent measures and are "
        "never combined into one percentage.",
        "",
        "| Binary | Implemented | Verified | Stubs (excluded) |",
        "| --- | ---: | ---: | ---: |",
    ]
    for card in cards:
        estimate = "*" if card["estimate"] else ""
        covered = card.get("covered", 0)
        extra = f" + {covered} covered" if covered else ""
        pct = 100.0 * card["ported"] / max(card["total"], 1)
        lines.append(
            f"| `{card['name']}` | {card['ported']}/{card['total']} ({pct:.1f}%){estimate}{extra} "
            f"| {card['verified']} | {card.get('stubs', 0)} |"
        )
    lines += [
        "",
        f"Note: PS2 `SLUS_206.71` supplies linker "
        f"naming evidence only, without function coverage. Installer/bootstrap "
        f"helpers (`DrvMgt.dll`, `INet.dll`, `IJoy.dll`, codecs) are unmeasured "
        f"boundaries, not zero ports.",
        "",
        f"Script VM: {overlay['vm']['decoded_base']} base + "
        f"{overlay['vm']['decoded_entity']} entity opcodes decoded; executing "
        f"frontier advances with the probe ({overlay['vm']['executing_frontier']}).",
        "",
        f"Gap: {overlay['gap_note']}",
        "",
    ]
    return "\n".join(lines)


def build():
    libraries, ports = load_ledger()
    overlay = load_overlay()
    validate_overlay(overlay, libraries, ledger_ports_by_binary(ports))
    cards = aggregate(libraries, ports, overlay)
    svgs = {}
    for card in cards:
        slug = (
            card["name"]
            .lower()
            .replace(".dll", "")
            .replace(".exe", "")
            .replace(" (supplied configuration)", "")
            .replace(" ", "-")
        )
        svgs[f"docs/rewrite/{slug}.svg"] = render_svg(card)
    return render_fragment(cards, overlay), svgs, cards


def splice_readme(fragment):
    text = README.read_text(encoding="utf-8")
    if START not in text or END not in text:
        raise ValueError("README rewrite markers missing")
    before, rest = text.split(START, 1)
    _, after = rest.split(END, 1)
    return before + START + "\n" + fragment + "\n" + END + after


def main(argv):
    write = "--write" in argv
    check = "--check" in argv
    if write == check:
        print("usage: rewrite_progress.py --write | --check")
        return 2
    fragment, svgs, cards = build()
    if check:
        current = README.read_text(encoding="utf-8")
        if splice_readme(fragment) != current:
            print("README rewrite fragment differs; run --write")
            return 1
        for path, content in svgs.items():
            existing = ROOT / path
            if not existing.exists() or existing.read_text(encoding="utf-8") != content:
                print(f"SVG differs: {path}; run --write")
                return 1
        for card in cards:
            print(
                f"{card['name']}: {card['ported']}/{card['total']} "
                f"implemented, {card['verified']} verified"
            )
        print("rewrite progress check passed")
        return 0
    README.write_text(splice_readme(fragment), encoding="utf-8")
    for path, content in svgs.items():
        target = ROOT / path
        target.parent.mkdir(parents=True, exist_ok=True)
        target.write_text(content, encoding="utf-8")
    print("rewrite progress written")
    return 0


if __name__ == "__main__":
    sys.exit(main(sys.argv[1:]))
