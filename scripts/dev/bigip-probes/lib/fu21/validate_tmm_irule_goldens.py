#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Validate captured BIG-IP Tcl instruction streams and command maps."""

import argparse
import json
import re
from collections import Counter
from itertools import accumulate, pairwise
from pathlib import Path


def command_map(record):
    data = bytes.fromhex(record["command_map_hex"])
    offsets = record["command_map_offsets"] + [len(data)]
    streams = []
    for index, (start, end) in enumerate(pairwise(offsets)):
        values = []
        while start < end:
            if data[start] == 0xFF:
                start += 1
                width = 4
            else:
                width = 1
            values.append(
                int.from_bytes(data[start : start + width], "big", signed=index == 2)
            )
            start += width
        if start != end or len(values) != record["command_count"]:
            raise ValueError("invalid encoded command map")
        streams.append(values)
    return zip(accumulate(streams[0]), streams[1], accumulate(streams[2]), streams[3])


def validate(record, source, spec, frequencies):
    code = bytes.fromhex(record["code_hex"])
    literals = record["literal_hex"]
    starts = set()
    jumps = []
    pc = 0
    while pc < len(code):
        starts.add(pc)
        opcode = code[pc]
        if opcode not in spec:
            raise ValueError(f"unknown opcode {opcode:#04x} at PC {pc}")
        inst = spec[opcode]
        end = pc + inst["size"]
        if end > len(code):
            raise ValueError(f"truncated instruction at PC {pc}")
        mnemonic = inst["mnemonic"]
        operand = code[pc + 1 : end]
        if mnemonic.startswith("jump"):
            jumps.append(pc + int.from_bytes(operand, "big", signed=True))
        if mnemonic in ("push1", "push4") and int.from_bytes(operand, "big") >= len(
            literals
        ):
            raise ValueError(f"literal index outside table at PC {pc}")
        frequencies[mnemonic] += 1
        pc = end

    if any(target not in starts for target in jumps):
        raise ValueError("jump target outside instruction boundaries")
    for pc, code_length, offset, source_length in command_map(record):
        if pc not in starts or not 0 <= code_length <= len(code) - pc:
            raise ValueError("command map points outside code")
        if not 0 <= offset <= offset + source_length <= len(source):
            raise ValueError("command map points outside source")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("opcode_table", type=Path)
    parser.add_argument("source_export", type=Path)
    parser.add_argument("capture", type=Path)
    args = parser.parse_args()
    spec = {
        row["opcode"]: row
        for row in json.loads(args.opcode_table.read_text())["instructions"]
    }
    scf = args.source_export.read_bytes()
    headers = list(re.finditer(rb"^ltm rule (\S+) \{", scf, re.MULTILINE))
    ends = [h.start() for h in headers[1:]] + [len(scf)]
    bodies = {h[1].decode(): scf[h.end() : end] for h, end in zip(headers, ends)}
    frequencies = Counter()
    coverage = Counter()
    count = 0
    for count, line in enumerate(args.capture.read_text().splitlines(), 1):
        row = json.loads(line)
        source = bytes.fromhex(row["source_hex"])
        owners = [name for name, body in bodies.items() if source and source in body]
        if not owners:
            parser.error(f"record {count}: compiled source is absent from the export")
        try:
            validate(row, source, spec, frequencies)
        except ValueError as error:
            parser.error(f"record {count}: {error}")
        coverage.update(owners)
    if count == 0:
        parser.error("capture is empty")
    print(
        json.dumps(
            {
                "records": count,
                "exported_rules": len(bodies),
                "matched_rules": len(coverage),
                "records_by_rule_including_shared_bodies": dict(
                    sorted(coverage.items())
                ),
                "opcode_counts": dict(sorted(frequencies.items())),
            },
            indent=2,
        )
    )


if __name__ == "__main__":
    main()
