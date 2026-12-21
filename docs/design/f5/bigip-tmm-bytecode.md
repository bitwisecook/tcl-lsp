# BIG-IP TMM instruction encoding

`tcl_bytecode::tmm::BIGIP_21_1_0_1_0_0_26` defines the instruction stream
for BIG-IP 21.1.0.1 build 0.0.26. Each descriptor supplies the byte, mnemonic,
declared stack effect and inline operand layout. The first 98 entries,
`0x00`–`0x61`, use the Tcl 8.4.19 instruction table. The four one-byte
iRules comparisons consume two Tcl objects and push an integer Boolean.

| Byte | Mnemonic |
| --- | --- |
| `0x62` | `contains` |
| `0x63` | `starts_with` |
| `0x64` | `ends_with` |
| `0x65` | `matches_regex` |

`Encoding::decode` returns opcode descriptors, PCs and signed or unsigned
operand values. Four-byte values are big-endian. Branch displacements are
signed and relative to the opcode PC. Unknown bytes and truncated operands
report the instruction PC.

`Encoding::encode_instruction` accepts any native opcode in the table.
`Encoding::encode_function` takes laid-out compiler assembly, resolves
symbolic jumps and emits the instructions with direct native equivalents.
The legacy math-call and foreach pairs have raw descriptors for decoding and
encoding by byte. Other internal operations without a direct TMM byte return
an error. The profile encodes instruction streams only. A loadable TMM
artifact also requires literal, source-map, exception and auxiliary data.

The native table uses explicit IDs independent of the internal `Op` enum.
