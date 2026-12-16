// tcl-lsp — a language server and toolchain for Tcl
// Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
//
// This program is free software: you can redistribute it and/or modify
// it under the terms of the GNU Affero General Public License as published by
// the Free Software Foundation, either version 3 of the License, or
// (at your option) any later version.
//
// This program is distributed in the hope that it will be useful,
// but WITHOUT ANY WARRANTY; without even the implied warranty of
// MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
// GNU Affero General Public License for more details.
//
// You should have received a copy of the GNU Affero General Public License
// along with this program.  If not, see <https://www.gnu.org/licenses/>.
//
// SPDX-License-Identifier: AGPL-3.0-or-later

//! Minimal PCAPNG reader/writer for `f5 pcap-remap`.
//!
//! PCAPNG is a chain of variably-sized blocks, each with
//! `[block_type:4][block_total_length:4][body...][block_total_length:4]`.
//! For our purposes we recognise SHB (sets section endianness), IDB (gives the
//! per-interface link-layer type) and EPB (the packet); every other block is
//! round-tripped byte-for-byte.

use pcap_parser::pcapng::{Block, parse_block_be, parse_block_le, parse_sectionheaderblock};
use pcap_parser::traits::PcapNGPacketBlock;

use crate::error::BigipError;

/// Section Header Block.
pub const BLOCK_TYPE_SHB: u32 = 0x0A0D_0D0A;
/// Interface Description Block.
pub const BLOCK_TYPE_IDB: u32 = 0x0000_0001;
/// Enhanced Packet Block.
pub const BLOCK_TYPE_EPB: u32 = 0x0000_0006;
/// Name Resolution Block.
pub const BLOCK_TYPE_NRB: u32 = 0x0000_0004;
/// Decryption Secrets Block.
pub const BLOCK_TYPE_DSB: u32 = 0x0000_000A;

/// NRB record type: end-of-records sentinel.
pub const NRB_RECORD_END: u16 = 0x0000;
/// NRB record type: IPv4 address → name(s).
pub const NRB_RECORD_IPV4: u16 = 0x0001;
/// NRB record type: IPv6 address → name(s).
pub const NRB_RECORD_IPV6: u16 = 0x0002;

/// DSB secrets type: NSS-format TLS keylog text (`"TLSK"`).
pub const DSB_SECRETS_TYPE_TLS: u32 = 0x544C_534B;

/// Per-section endianness.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Endian {
    /// Little-endian section.
    Little,
    /// Big-endian section.
    Big,
}

impl Endian {
    fn u32(self, b: [u8; 4]) -> u32 {
        match self {
            Endian::Little => u32::from_le_bytes(b),
            Endian::Big => u32::from_be_bytes(b),
        }
    }
    fn u32_bytes(self, v: u32) -> [u8; 4] {
        match self {
            Endian::Little => v.to_le_bytes(),
            Endian::Big => v.to_be_bytes(),
        }
    }
    fn u16_bytes(self, v: u16) -> [u8; 2] {
        match self {
            Endian::Little => v.to_le_bytes(),
            Endian::Big => v.to_be_bytes(),
        }
    }
}

/// One raw block read from a PCAPNG file.
#[derive(Clone, Debug)]
pub struct PcapngBlock {
    /// Block type tag.
    pub block_type: u32,
    /// Body bytes between the two `block_total_length` fields.
    pub body: Vec<u8>,
    /// Section endianness in force for this block.
    pub endian: Endian,
    /// EPB only: interface id.
    pub interface_id: Option<u32>,
    /// EPB only: captured length.
    pub captured_len: Option<u32>,
    /// EPB only: original length.
    pub original_len: Option<u32>,
    /// EPB only: timestamp high half.
    pub timestamp_high: Option<u32>,
    /// EPB only: timestamp low half.
    pub timestamp_low: Option<u32>,
    /// EPB only: the captured packet bytes (mutated in place by the rewriter).
    pub packet_data: Option<Vec<u8>>,
    /// EPB only: trailing option bytes after the (padded) packet data.
    pub options: Option<Vec<u8>>,
    /// IDB only: the link-layer type.
    pub linktype: Option<u16>,
}

fn pad32(n: usize) -> usize {
    (n + 3) & !3
}

/// True iff `four_bytes` is the PCAPNG SHB block-type magic.
#[must_use]
pub fn is_pcapng_magic(four_bytes: &[u8]) -> bool {
    four_bytes.len() >= 4
        && u32::from_le_bytes([four_bytes[0], four_bytes[1], four_bytes[2], four_bytes[3]])
            == BLOCK_TYPE_SHB
}

/// Read every block from `data`, retaining its original body and options.
///
/// # Errors
/// Returns [`BigipError::Pcapng`] on a malformed or truncated block stream.
pub fn read_blocks(mut data: &[u8]) -> Result<Vec<PcapngBlock>, BigipError> {
    if !is_pcapng_magic(data) {
        return Err(BigipError::pcapng(
            "pcapng: first block must be SHB (0x0a0d0d0a)",
        ));
    }
    let mut endian = Endian::Little;
    let mut out = Vec::new();
    while !data.is_empty() {
        let parsed = if is_pcapng_magic(data) {
            parse_sectionheaderblock(data)
                .map(|(rest, section)| (rest, Block::SectionHeader(section)))
        } else {
            match endian {
                Endian::Little => parse_block_le(data),
                Endian::Big => parse_block_be(data),
            }
        };
        let (rest, parsed) =
            parsed.map_err(|_| BigipError::pcapng("pcapng: malformed or truncated block"))?;
        if let Block::SectionHeader(section) = &parsed {
            endian = if section.big_endian() {
                Endian::Big
            } else {
                Endian::Little
            };
        }
        let size = data.len() - rest.len();
        if size < 12 || !size.is_multiple_of(4) {
            return Err(BigipError::pcapng(format!(
                "pcapng: invalid block_total_length {size}"
            )));
        }
        let raw = &data[..size];
        let raw_len = endian.u32(raw[size - 4..].try_into().expect("trailing length"));
        if raw_len as usize != size {
            return Err(BigipError::pcapng(
                "pcapng: trailing length does not match header",
            ));
        }
        let block_type = endian.u32(raw[..4].try_into().expect("block type"));
        let mut entry = block(block_type, raw[8..size - 4].to_vec(), endian);
        match parsed {
            Block::InterfaceDescription(interface) => {
                entry.linktype =
                    Some(u16::try_from(interface.linktype.0).expect("PCAPNG link type is a u16"));
            }
            Block::EnhancedPacket(packet) => {
                let options_offset = 20 + packet.raw_packet_data().len();
                entry.interface_id = Some(packet.if_id);
                entry.timestamp_high = Some(packet.ts_high);
                entry.timestamp_low = Some(packet.ts_low);
                entry.captured_len = Some(packet.caplen);
                entry.original_len = Some(packet.origlen);
                entry.packet_data = Some(packet.packet_data().to_vec());
                entry.options = Some(entry.body[options_offset..].to_vec());
            }
            _ => {}
        }
        out.push(entry);
        data = rest;
    }
    Ok(out)
}

fn block(block_type: u32, body: Vec<u8>, endian: Endian) -> PcapngBlock {
    PcapngBlock {
        block_type,
        body,
        endian,
        interface_id: None,
        captured_len: None,
        original_len: None,
        timestamp_high: None,
        timestamp_low: None,
        packet_data: None,
        options: None,
        linktype: None,
    }
}

/// Serialise `block` to `out`.
///
/// # Errors
/// Returns [`BigipError::Pcapng`] when an EPB's mutated packet is not
/// length-preserving.
pub fn write_block(out: &mut Vec<u8>, block: &PcapngBlock) -> Result<(), BigipError> {
    let endian = block.endian;
    let rebuilt_epb = if block.block_type == BLOCK_TYPE_EPB
        && let Some(packet) = block.packet_data.as_ref()
        && let Some(captured) = block.captured_len
        && let Some(original) = block.original_len
        && let Some(options) = block.options.as_ref()
    {
        let cap_len = packet.len();
        // A length that does not fit in a u32 cannot match the stored
        // captured length and is reported as a (non-length-preserving) change.
        if u32::try_from(cap_len) != Ok(captured) {
            return Err(BigipError::pcapng(format!(
                "pcapng: EPB packet length changed ({cap_len} != {captured}); \
                 the rewriter must be length-preserving"
            )));
        }
        let mut b = Vec::new();
        b.extend_from_slice(&endian.u32_bytes(block.interface_id.unwrap_or(0)));
        b.extend_from_slice(&endian.u32_bytes(block.timestamp_high.unwrap_or(0)));
        b.extend_from_slice(&endian.u32_bytes(block.timestamp_low.unwrap_or(0)));
        // Equal to `captured` (a u32) by the length-preserving check above.
        b.extend_from_slice(&endian.u32_bytes(captured));
        b.extend_from_slice(&endian.u32_bytes(original));
        b.extend_from_slice(packet);
        b.resize(b.len() + (pad32(cap_len) - cap_len), 0);
        b.extend_from_slice(options);
        Some(b)
    } else {
        None
    };
    let body: Vec<u8> = rebuilt_epb.unwrap_or_else(|| block.body.clone());

    // PCAPNG block_total_length is a 32-bit field; a single block never
    // approaches 4 GiB in our remap workloads.
    let block_total_len = u32::try_from(12 + body.len()).expect("pcapng block fits in u32 length");
    out.extend_from_slice(&endian.u32_bytes(block.block_type));
    out.extend_from_slice(&endian.u32_bytes(block_total_len));
    out.extend_from_slice(&body);
    out.extend_from_slice(&endian.u32_bytes(block_total_len));
    Ok(())
}

/// Build a Name Resolution Block (NRB) from per-address name lists.
///
/// `v4_names` maps 4-byte big-endian IPv4 packed addresses to a list of UTF-8
/// names; `v6_names` maps 16-byte big-endian IPv6 packed addresses similarly.
/// The order of the slices is preserved. A terminating `nrb_record_end`
/// (type 0, length 0) record is always emitted, per the PCAPNG spec.
///
/// # Panics
/// Panics if a v4 address is not 4 bytes or a v6 address is not 16 bytes
/// (callers always pass packed addresses).
#[must_use]
pub fn build_nrb_block(
    endian: Endian,
    v4_names: &[([u8; 4], Vec<String>)],
    v6_names: &[([u8; 16], Vec<String>)],
) -> PcapngBlock {
    let mut body: Vec<u8> = Vec::new();

    let mut append_record = |rec_type: u16, addr: &[u8], names: &[String]| {
        let mut names_blob: Vec<u8> = Vec::new();
        for n in names {
            if n.is_empty() {
                continue;
            }
            names_blob.extend_from_slice(n.as_bytes());
            names_blob.push(0);
        }
        if names_blob.is_empty() {
            return;
        }
        let mut value: Vec<u8> = Vec::with_capacity(addr.len() + names_blob.len());
        value.extend_from_slice(addr);
        value.extend_from_slice(&names_blob);
        body.extend_from_slice(&endian.u16_bytes(rec_type));
        // An NRB record value (packed address + name blob) fits a 16-bit length.
        let value_len = u16::try_from(value.len()).expect("nrb record fits in u16 length");
        body.extend_from_slice(&endian.u16_bytes(value_len));
        body.extend_from_slice(&value);
        let pad = value.len().wrapping_neg() & 3;
        body.resize(body.len() + pad, 0);
    };

    for (addr, names) in v4_names {
        append_record(NRB_RECORD_IPV4, addr, names);
    }
    for (addr, names) in v6_names {
        append_record(NRB_RECORD_IPV6, addr, names);
    }

    // End-of-records sentinel — required even with no name records.
    body.extend_from_slice(&endian.u16_bytes(NRB_RECORD_END));
    body.extend_from_slice(&endian.u16_bytes(0));

    block(BLOCK_TYPE_NRB, body, endian)
}

/// Build a Decryption Secrets Block (DSB) carrying `secrets_data`.
#[must_use]
pub fn build_dsb_block(endian: Endian, secrets_type: u32, secrets_data: &[u8]) -> PcapngBlock {
    let mut body: Vec<u8> = Vec::new();
    body.extend_from_slice(&endian.u32_bytes(secrets_type));
    // DSB secrets length is a 32-bit field; key-log payloads are far smaller.
    let secrets_len = u32::try_from(secrets_data.len()).expect("dsb secrets fit in u32 length");
    body.extend_from_slice(&endian.u32_bytes(secrets_len));
    body.extend_from_slice(secrets_data);
    let pad = secrets_data.len().wrapping_neg() & 3;
    body.resize(body.len() + pad, 0);
    block(BLOCK_TYPE_DSB, body, endian)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_mixed_endian_sections_and_preserves_packet_options() {
        let mut bytes = Vec::new();
        let options: Vec<u8> = [0, 0, 0, 0].into();
        for (endian, linktype) in [(Endian::Little, 1), (Endian::Big, 101)] {
            let section_body = [
                endian.u32_bytes(0x1A2B_3C4D).as_slice(),
                &endian.u16_bytes(1),
                &endian.u16_bytes(0),
                &[0xff; 8],
            ]
            .concat();
            let interface_body = [
                endian.u16_bytes(linktype).as_slice(),
                &[0, 0],
                &endian.u32_bytes(65_535),
            ]
            .concat();
            let mut packet = block(BLOCK_TYPE_EPB, Vec::new(), endian);
            packet.interface_id = Some(0);
            packet.captured_len = Some(3);
            packet.original_len = Some(5);
            packet.packet_data = Some(vec![1, 2, 3]);
            packet.options = Some(options.clone());
            write_block(&mut bytes, &block(BLOCK_TYPE_SHB, section_body, endian)).unwrap();
            write_block(&mut bytes, &block(BLOCK_TYPE_IDB, interface_body, endian)).unwrap();
            write_block(&mut bytes, &packet).unwrap();
        }

        let blocks = read_blocks(&bytes).unwrap();
        assert_eq!(blocks.len(), 6);
        assert_eq!(blocks[1].linktype, Some(1));
        assert_eq!(blocks[4].linktype, Some(101));
        assert_eq!(blocks[5].endian, Endian::Big);
        assert_eq!(blocks[5].packet_data.as_deref(), Some([1, 2, 3].as_slice()));
        assert_eq!(blocks[5].options.as_deref(), Some(options.as_slice()));

        let mut rewritten = Vec::new();
        for block in &blocks {
            write_block(&mut rewritten, block).unwrap();
        }
        assert_eq!(rewritten, bytes);

        *bytes.last_mut().unwrap() ^= 1;
        assert!(read_blocks(&bytes).is_err());
    }

    #[test]
    fn nrb_round_trips_with_records_and_sentinel() {
        let v4 = vec![(
            [10u8, 0, 0, 1],
            vec!["vs-a".to_owned(), "irule-b".to_owned()],
        )];
        let v6: Vec<([u8; 16], Vec<String>)> = vec![];
        let block = build_nrb_block(Endian::Little, &v4, &v6);
        assert_eq!(block.block_type, BLOCK_TYPE_NRB);
        // record: type(0001) len(0010) addr(4) "vs-a\0irule-b\0" = 4+5+8=17 -> pad to 20
        // The value length is 17 (not padded).
        let b = &block.body;
        // First record header.
        assert_eq!(u16::from_le_bytes([b[0], b[1]]), NRB_RECORD_IPV4);
        assert_eq!(u16::from_le_bytes([b[2], b[3]]), 17);
        assert_eq!(&b[4..8], &[10, 0, 0, 1]);
        // Padded to a multiple of 4: 4(hdr)+17(value)=21 -> +3 pad = 24, then end sentinel(4).
        assert_eq!(b.len(), 24 + 4);
        // End sentinel.
        let tail = &b[b.len() - 4..];
        assert_eq!(u16::from_le_bytes([tail[0], tail[1]]), NRB_RECORD_END);
        assert_eq!(u16::from_le_bytes([tail[2], tail[3]]), 0);
    }

    #[test]
    fn dsb_carries_padded_secrets() {
        let block = build_dsb_block(Endian::Little, DSB_SECRETS_TYPE_TLS, b"abc");
        assert_eq!(block.block_type, BLOCK_TYPE_DSB);
        let b = &block.body;
        assert_eq!(
            u32::from_le_bytes([b[0], b[1], b[2], b[3]]),
            DSB_SECRETS_TYPE_TLS
        );
        assert_eq!(u32::from_le_bytes([b[4], b[5], b[6], b[7]]), 3);
        assert_eq!(&b[8..11], b"abc");
        // 3 bytes secrets -> 1 byte padding.
        assert_eq!(b.len(), 8 + 3 + 1);
        assert_eq!(b[11], 0);
    }

    #[test]
    fn empty_nrb_is_just_the_sentinel() {
        let block = build_nrb_block(Endian::Big, &[], &[]);
        assert_eq!(block.body, vec![0, 0, 0, 0]);
    }
}
