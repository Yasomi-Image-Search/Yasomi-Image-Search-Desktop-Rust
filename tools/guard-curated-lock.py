"""Reject unrelated resolver changes in the hosted Serde 1.0.230 refresh."""
import pathlib
import re
import sys


def require(condition, message):
    if not condition:
        raise SystemExit(message)


def field(block, name):
    match = re.search(r'^' + re.escape(name) + r' = "([^"]*)"$', block, re.M)
    return match.group(1) if match else None


def packages(path):
    raw = pathlib.Path(path).read_text(encoding="utf-8")
    require(re.search(r'^version = 4$', raw, re.M), "Expected Cargo.lock format 4")
    blocks = [block.strip() for block in raw.split("\n[[package]]\n")[1:]]
    result = {}
    for block in blocks:
        key = (field(block, "name"), field(block, "version"), field(block, "source"))
        require(key[0] and key[1] and key not in result, "Invalid or duplicate package identity")
        result[key] = block
    require(result, "Empty package graph")
    return result


def omit(block, names):
    return "\n".join(line for line in block.splitlines() if not any(line.startswith(name + " = ") for name in names))


before = packages(sys.argv[1])
after = packages(sys.argv[2])
allowed = {"serde", "serde_core", "serde_derive", "yasomi-engine"}
require(
    {key: block for key, block in before.items() if key[0] not in allowed}
    == {key: block for key, block in after.items() if key[0] not in allowed},
    "Unrelated package version, checksum, source or dependency edges changed",
)
for name in sorted(allowed):
    old = [block for key, block in before.items() if key[0] == name]
    new = [block for key, block in after.items() if key[0] == name]
    require(len(old) == len(new) == 1, "Expected one package for " + name)
    if name == "yasomi-engine":
        manifest = pathlib.Path(sys.argv[3]).read_text(encoding="utf-8")
        revision = re.search(r'^yasomi-engine = \{[^\n]*rev = "([0-9a-f]{40})"', manifest, re.M)
        require(revision, "Missing reviewed engine revision")
        base = "git+https://github.com/Yasomi-Image-Search/Yasomi-Image-Search-Engine?rev="
        require(field(new[0], "source") == base + revision[1] + "#" + revision[1], "Unexpected engine source")
        require(omit(old[0], {"source"}) == omit(new[0], {"source"}), "Engine package/dependency edges changed")
    else:
        require(field(new[0], "version") == "1.0.230", "Unexpected curated version for " + name)
        require(re.fullmatch(r"[0-9a-f]{64}", field(new[0], "checksum") or ""), "Missing registry checksum")
        require(omit(old[0], {"version", "checksum"}) == omit(new[0], {"version", "checksum"}), "Serde source or dependency edges changed")
print("Curated Serde triplet is 1.0.230; unrelated package versions, checksums and edges preserved.")
