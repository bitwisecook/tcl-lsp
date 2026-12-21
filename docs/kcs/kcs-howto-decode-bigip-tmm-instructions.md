# KCS: How do I decode BIG-IP TMM instructions?

> **Audience:** Contributor
> **Type:** How-To

## Applies to

Rust contributors working with BIG-IP TMM 21.1.0.1 build 0.0.26

## Question

How do I decode the instruction bytes in a compiled iRule?

## Before you start

Have the compiled body's instruction bytes. Keep the literal table handy
if you need to resolve literal references.

## Answer

1. Pass the instruction bytes to
   `tcl_bytecode::tmm::BIGIP_21_1_0_1_0_0_26.decode(&code)`.
2. Read the byte offset, mnemonic and inline operands from each result.
3. Add a branch displacement to the branch instruction's byte offset to find
   its destination. For `push1` and `push4`, look up the operand in the
   compiled body's literal table.

## How to tell it worked

The decoder returns a list of instructions. If an error identifies a byte
offset, check the BIG-IP build and whether the instruction stream is complete.

## Related

- [KCS index](README.md)
- [Glossary](../GLOSSARY.md#tmm-instruction-encoding)
- [TMM instruction encoding](../design/f5/bigip-tmm-bytecode.md)
