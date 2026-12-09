#!/usr/bin/env python3
# SPDX-License-Identifier: AGPL-3.0-or-later
"""Capture source-matched Tcl ByteCode records on the verified BIG-IP VADC build.

Run on BIG-IP with the TMM PID as the argument and a TMSH rule export on
stdin. Writes JSON lines containing only matched records. Reads process
memory without attaching a debugger or stopping TMM.
"""

import hashlib
import json
import os
import struct
import sys
from collections import Counter

TMM_SHA256 = "c512cab24c2b5430f9b9e29f74b8d051972810d937d6e83a3e129f8e3afb3ada"
HEADER_SIZE = 168
CODE_POINTER_OFFSET = 104
MAX_BLOCK = 2**20
PAGE_GROUP = 2**24
LIMIT = 12 * 2**30


def capture(pid, rules):
    proc = f"/proc/{pid}"
    with open(f"{proc}/exe", "rb") as binary:
        if hashlib.sha256(binary.read()).hexdigest() != TMM_SHA256:
            raise ValueError("unsupported TMM binary")
    with open(f"{proc}/maps") as maps:
        regions = []
        for line in maps:
            address, perms, offset, _device, _inode, *path = line.split()
            private_heap = perms == "rw-p" and (not path or path[0] == "[heap]")
            tmm_heap = (
                perms == "rw-s" and path and path[0].startswith("/dev/mprov/tmm/")
            )
            if private_heap or tmm_heap:
                regions.append(tuple(int(part, 16) for part in address.split("-")))

    counts = Counter()
    fd = os.open(f"{proc}/mem", os.O_RDONLY)

    def read(address, size):
        if not 0 < address < 2**47 or not 0 <= size <= MAX_BLOCK:
            return b""
        try:
            return os.pread(fd, size, address)
        except OSError:
            return b""

    def record(header, base):
        counts["header candidates"] += 1
        refcount = struct.unpack_from("<i", header, 28)[0]
        source_ptr = struct.unpack_from("<Q", header, 40)[0]
        commands, source_size, code_size, literals = struct.unpack_from(
            "<4i", header, 64
        )
        if not (
            0 < refcount < 10000
            and 0 < commands <= code_size
            and 0 < source_size <= len(rules)
            and 0 < code_size <= MAX_BLOCK
            and 0 <= literals <= 65536
        ):
            return
        counts["valid dimensions"] += 1
        source = read(source_ptr, source_size)
        if len(source) != source_size or not source.strip() or source not in rules:
            return
        counts["source matches"] += 1
        code_ptr, objects, _, _, *maps = struct.unpack_from("<8Q", header, 104)
        code = read(code_ptr, code_size)
        if len(code) != code_size or code[-1] != 0:
            return
        if not code_ptr + code_size <= objects <= code_ptr + code_size + 7:
            return
        map_size = struct.unpack_from("<i", header, 88)[0]
        if not (
            0 < map_size <= MAX_BLOCK
            and objects <= maps[0]
            and sorted(maps) == maps
            and maps[-1] < maps[0] + map_size
        ):
            return
        command_map = read(maps[0], map_size)
        if len(command_map) != map_size:
            return
        array = read(objects, literals * 8)
        if len(array) != literals * 8:
            return
        values = []
        for (object_ptr,) in struct.iter_unpack("<Q", array):
            obj = read(object_ptr, 32)
            if len(obj) != 32:
                return
            # This build's Tcl_Obj stores length at +4 and bytes at +8.
            length, pointer = struct.unpack_from("<iQ", obj, 4)
            value = read(pointer, length)
            values.append(value.hex() if pointer and len(value) == length else None)
        if read(base, HEADER_SIZE) != header or read(code_ptr, code_size) != code:
            return
        return {
            "source_hex": source.hex(),
            "code_hex": code.hex(),
            "literal_hex": values,
            "command_count": commands,
            "max_stack_depth": struct.unpack_from("<i", header, 96)[0],
            "command_map_hex": command_map.hex(),
            "command_map_offsets": [p - maps[0] for p in maps],
        }

    scanned = 0
    seen = set()
    try:
        for start, stop in regions:
            for address in range(start, stop, MAX_BLOCK):
                size = min(MAX_BLOCK, stop - address)
                if scanned + size > LIMIT:
                    raise ValueError("memory scan reached its byte limit")
                scanned += size
                data = read(address, size)
                counts["readable bytes"] += len(data)
                end = address + len(data)
                for group in range(
                    address // PAGE_GROUP, (end + HEADER_SIZE) // PAGE_GROUP + 1
                ):
                    marker = struct.pack("<Q", group)[0:5]
                    offset = data.find(marker)
                    while offset >= 0:
                        pointer_index = offset - 3
                        pointer_addr = address + pointer_index
                        base = pointer_addr - CODE_POINTER_OFFSET
                        if pointer_index >= 0 and pointer_addr % 8 == 0:
                            pointer = struct.unpack_from("<Q", data, pointer_index)[0]
                            if pointer == base + HEADER_SIZE:
                                header = read(base, HEADER_SIZE)
                                if len(header) == HEADER_SIZE:
                                    result = record(header, base)
                                    if result:
                                        line = json.dumps(result, sort_keys=True)
                                        if line not in seen:
                                            seen.add(line)
                                            print(line, flush=True)
                        offset = data.find(marker, offset + 1)
    finally:
        os.close(fd)
        print(dict(counts), file=sys.stderr)
        print(
            f"Scanned {scanned} mapped bytes. Matched {len(seen)} unique records.",
            file=sys.stderr,
        )


if __name__ == "__main__":
    capture(int(sys.argv[1]), sys.stdin.buffer.read())
