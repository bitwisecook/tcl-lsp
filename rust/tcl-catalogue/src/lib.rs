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

//! The shipped command-surface list.
//!
//! Every entry point installs [`SHIPPED`] through [`install`] before its
//! first registry read, or, when it also links `tcl-spectcl`, the shipped
//! list plus Jim's `SpecTcl` surface through [`install_with!`]. Generic crates
//! never depend on this crate: they read whatever set the entry point
//! installed ([design](../../docs/design/registry/registry-split/03-extract-crates.md)).

use tcl_registry::{InstallConflict, Surface, SurfaceSet};

pub use tcl_registry::model::ingress::{
    optional_profile_for_dialect, profile_for_dialect, registry_for_dialect,
    registry_for_dialect_profile, resolve_environment as environment_for_dialect,
    stated_profile_for_dialect, static_context_for as context_for_dialect,
    static_context_for_profile as context_for_dialect_profile,
    static_document_context_for as document_context_for_dialect,
    static_document_context_for_profile as document_context_for_profile,
};

/// The surfaces every full-catalogue entry point installs, in install order.
pub static SHIPPED: &[&Surface] = &[
    &tcl_dialect_jim::PRE_SURFACE,
    &tcl_dialect_tcl::SURFACE,
    &tcl_dialect_jim::SURFACE,
    &tcl_lib_stdlib_core::SURFACE,
    &tcl_lib_http::SURFACE,
    &tcl_lib_msgcat::SURFACE,
    &tcl_lib_platform::SURFACE,
    &tcl_lib_safe::SURFACE,
    &tcl_lib_cookiejar::SURFACE,
    &tcl_lib_opt::SURFACE,
    &tcl_lib_platform_shell::SURFACE,
    &tcl_lib_tcltest::SURFACE,
    &tcl_lib_test_harness::SURFACE,
    &tcl_lib_aes::SURFACE,
    &tcl_lib_ascii85::SURFACE,
    &tcl_lib_asn::SURFACE,
    &tcl_lib_autoproxy::SURFACE,
    &tcl_lib_base32::SURFACE,
    &tcl_lib_base32_core::SURFACE,
    &tcl_lib_base32_hex::SURFACE,
    &tcl_lib_base64::SURFACE,
    &tcl_lib_bee::SURFACE,
    &tcl_lib_bench::SURFACE,
    &tcl_lib_bench_in::SURFACE,
    &tcl_lib_bench_out_csv::SURFACE,
    &tcl_lib_bench_out_text::SURFACE,
    &tcl_lib_bibtex::SURFACE,
    &tcl_lib_blowfish::SURFACE,
    &tcl_lib_cksum::SURFACE,
    &tcl_lib_clay::SURFACE,
    &tcl_lib_cmdline::SURFACE,
    &tcl_lib_comm::SURFACE,
    &tcl_lib_control::SURFACE,
    &tcl_lib_counter::SURFACE,
    &tcl_lib_crc16::SURFACE,
    &tcl_lib_crc32::SURFACE,
    &tcl_lib_cron::SURFACE,
    &tcl_lib_csv::SURFACE,
    &tcl_lib_debug::SURFACE,
    &tcl_lib_defer::SURFACE,
    &tcl_lib_des::SURFACE,
    &tcl_lib_dns::SURFACE,
    &tcl_lib_doctools::SURFACE,
    &tcl_lib_doctools_changelog::SURFACE,
    &tcl_lib_doctools_cvs::SURFACE,
    &tcl_lib_doctools_html_cssdefaults::SURFACE,
    &tcl_lib_doctools_idx::SURFACE,
    &tcl_lib_doctools_msgcat::SURFACE,
    &tcl_lib_doctools_nroff_man_macros::SURFACE,
    &tcl_lib_doctools_toc::SURFACE,
    &tcl_lib_fileutil::SURFACE,
    &tcl_lib_fileutil_magic_cgen::SURFACE,
    &tcl_lib_fileutil_magic_filetype::SURFACE,
    &tcl_lib_fileutil_magic_rt::SURFACE,
    &tcl_lib_fileutil_traverse::SURFACE,
    &tcl_lib_ftp::SURFACE,
    &tcl_lib_generator::SURFACE,
    &tcl_lib_gpx::SURFACE,
    &tcl_lib_grammar_fa_op::SURFACE,
    &tcl_lib_grammar_me_cpu::SURFACE,
    &tcl_lib_grammar_me_cpu_gasm::SURFACE,
    &tcl_lib_grammar_me_tcl::SURFACE,
    &tcl_lib_grammar_peg_interp::SURFACE,
    &tcl_lib_hook::SURFACE,
    &tcl_lib_html::SURFACE,
    &tcl_lib_htmlparse::SURFACE,
    &tcl_lib_imap4::SURFACE,
    &tcl_lib_inifile::SURFACE,
    &tcl_lib_interp::SURFACE,
    &tcl_lib_ip::SURFACE,
    &tcl_lib_irc::SURFACE,
    &tcl_lib_javascript::SURFACE,
    &tcl_lib_jpeg::SURFACE,
    &tcl_lib_json::SURFACE,
    &tcl_lib_lambda::SURFACE,
    &tcl_lib_ldap::SURFACE,
    &tcl_lib_log::SURFACE,
    &tcl_lib_logger::SURFACE,
    &tcl_lib_logger_utils::SURFACE,
    &tcl_lib_map_slippy::SURFACE,
    &tcl_lib_mapproj::SURFACE,
    &tcl_lib_markdown::SURFACE,
    &tcl_lib_math::SURFACE,
    &tcl_lib_math_bignum::SURFACE,
    &tcl_lib_math_calculus::SURFACE,
    &tcl_lib_math_combinatorics::SURFACE,
    &tcl_lib_math_complexnumbers::SURFACE,
    &tcl_lib_math_constants::SURFACE,
    &tcl_lib_math_decimal::SURFACE,
    &tcl_lib_math_exact::SURFACE,
    &tcl_lib_math_figurate::SURFACE,
    &tcl_lib_math_filters::SURFACE,
    &tcl_lib_math_fourier::SURFACE,
    &tcl_lib_math_fuzzy::SURFACE,
    &tcl_lib_math_geometry::SURFACE,
    &tcl_lib_math_interpolate::SURFACE,
    &tcl_lib_math_linearalgebra::SURFACE,
    &tcl_lib_math_optimize::SURFACE,
    &tcl_lib_math_pca::SURFACE,
    &tcl_lib_math_polynomials::SURFACE,
    &tcl_lib_math_probopt::SURFACE,
    &tcl_lib_math_rationalfunctions::SURFACE,
    &tcl_lib_math_roman::SURFACE,
    &tcl_lib_math_special::SURFACE,
    &tcl_lib_math_statistics::SURFACE,
    &tcl_lib_math_trig::SURFACE,
    &tcl_lib_md4::SURFACE,
    &tcl_lib_md5::SURFACE,
    &tcl_lib_md5crypt::SURFACE,
    &tcl_lib_mime::SURFACE,
    &tcl_lib_mkdoc::SURFACE,
    &tcl_lib_multiplexer::SURFACE,
    &tcl_lib_nameserv::SURFACE,
    &tcl_lib_nameserv_common::SURFACE,
    &tcl_lib_nameserv_server::SURFACE,
    &tcl_lib_namespacex::SURFACE,
    &tcl_lib_ncgi::SURFACE,
    &tcl_lib_nettool::SURFACE,
    &tcl_lib_nmea::SURFACE,
    &tcl_lib_oauth::SURFACE,
    &tcl_lib_otp::SURFACE,
    &tcl_lib_page_pluginmgr::SURFACE,
    &tcl_lib_page_util_flow::SURFACE,
    &tcl_lib_page_util_norm_lemon::SURFACE,
    &tcl_lib_page_util_norm_peg::SURFACE,
    &tcl_lib_page_util_peg::SURFACE,
    &tcl_lib_page_util_quote::SURFACE,
    &tcl_lib_picoirc::SURFACE,
    &tcl_lib_pki::SURFACE,
    &tcl_lib_png::SURFACE,
    &tcl_lib_pop3::SURFACE,
    &tcl_lib_processman::SURFACE,
    &tcl_lib_profiler::SURFACE,
    &tcl_lib_pt_peg::SURFACE,
    &tcl_lib_pt_rde::SURFACE,
    &tcl_lib_rc4::SURFACE,
    &tcl_lib_rcs::SURFACE,
    &tcl_lib_report::SURFACE,
    &tcl_lib_rest::SURFACE,
    &tcl_lib_ripemd128::SURFACE,
    &tcl_lib_ripemd160::SURFACE,
    &tcl_lib_sasl::SURFACE,
    &tcl_lib_sha1::SURFACE,
    &tcl_lib_sha256::SURFACE,
    &tcl_lib_simulation_annealing::SURFACE,
    &tcl_lib_simulation_montecarlo::SURFACE,
    &tcl_lib_simulation_random::SURFACE,
    &tcl_lib_smtp::SURFACE,
    &tcl_lib_smtpd::SURFACE,
    &tcl_lib_snit::SURFACE,
    &tcl_lib_soundex::SURFACE,
    &tcl_lib_stooop::SURFACE,
    &tcl_lib_oo_util::SURFACE,
    &tcl_lib_stringprep::SURFACE,
    &tcl_lib_struct_disjointset::SURFACE,
    &tcl_lib_struct_graph::SURFACE,
    &tcl_lib_struct_list::SURFACE,
    &tcl_lib_struct_map::SURFACE,
    &tcl_lib_struct_matrix::SURFACE,
    &tcl_lib_struct_pool::SURFACE,
    &tcl_lib_struct_prioqueue::SURFACE,
    &tcl_lib_struct_queue::SURFACE,
    &tcl_lib_struct_set::SURFACE,
    &tcl_lib_struct_stack::SURFACE,
    &tcl_lib_struct_tree::SURFACE,
    &tcl_lib_sum::SURFACE,
    &tcl_lib_tar::SURFACE,
    &tcl_lib_tcl_chan_cat::SURFACE,
    &tcl_lib_tcl_chan_core::SURFACE,
    &tcl_lib_tcl_chan_events::SURFACE,
    &tcl_lib_tcl_chan_facade::SURFACE,
    &tcl_lib_tcl_chan_fifo::SURFACE,
    &tcl_lib_tcl_chan_fifo2::SURFACE,
    &tcl_lib_tcl_chan_halfpipe::SURFACE,
    &tcl_lib_tcl_chan_memchan::SURFACE,
    &tcl_lib_tcl_chan_null::SURFACE,
    &tcl_lib_tcl_chan_nullzero::SURFACE,
    &tcl_lib_tcl_chan_random::SURFACE,
    &tcl_lib_tcl_chan_std::SURFACE,
    &tcl_lib_tcl_chan_string::SURFACE,
    &tcl_lib_tcl_chan_textwindow::SURFACE,
    &tcl_lib_tcl_chan_variable::SURFACE,
    &tcl_lib_tcl_chan_zero::SURFACE,
    &tcl_lib_tcl_randomseed::SURFACE,
    &tcl_lib_tcl_transform_adler32::SURFACE,
    &tcl_lib_tcl_transform_base64::SURFACE,
    &tcl_lib_tcl_transform_core::SURFACE,
    &tcl_lib_tcl_transform_counter::SURFACE,
    &tcl_lib_tcl_transform_crc32::SURFACE,
    &tcl_lib_tcl_transform_hex::SURFACE,
    &tcl_lib_tcl_transform_identity::SURFACE,
    &tcl_lib_tcl_transform_limitsize::SURFACE,
    &tcl_lib_tcl_transform_observe::SURFACE,
    &tcl_lib_tcl_transform_otp::SURFACE,
    &tcl_lib_tcl_transform_rot::SURFACE,
    &tcl_lib_tcl_transform_spacer::SURFACE,
    &tcl_lib_tcl_transform_zlib::SURFACE,
    &tcl_lib_term_ansi_code::SURFACE,
    &tcl_lib_term_ansi_code_attr::SURFACE,
    &tcl_lib_term_ansi_code_ctrl::SURFACE,
    &tcl_lib_term_ansi_code_macros::SURFACE,
    &tcl_lib_term_ansi_ctrl_unix::SURFACE,
    &tcl_lib_term_ansi_send::SURFACE,
    &tcl_lib_term_send::SURFACE,
    &tcl_lib_textutil::SURFACE,
    &tcl_lib_textutil_adjust::SURFACE,
    &tcl_lib_textutil_patch::SURFACE,
    &tcl_lib_textutil_repeat::SURFACE,
    &tcl_lib_textutil_split::SURFACE,
    &tcl_lib_textutil_string::SURFACE,
    &tcl_lib_textutil_tabify::SURFACE,
    &tcl_lib_textutil_trim::SURFACE,
    &tcl_lib_textutil_wcswidth::SURFACE,
    &tcl_lib_tie::SURFACE,
    &tcl_lib_tiff::SURFACE,
    &tcl_lib_time::SURFACE,
    &tcl_lib_uevent::SURFACE,
    &tcl_lib_unicode::SURFACE,
    &tcl_lib_units::SURFACE,
    &tcl_lib_uri::SURFACE,
    &tcl_lib_uuencode::SURFACE,
    &tcl_lib_uuid::SURFACE,
    &tcl_lib_websocket::SURFACE,
    &tcl_lib_yaml::SURFACE,
    &tcl_lib_yencode::SURFACE,
    &tcl_lib_zipfile_decode::SURFACE,
    &tcl_lib_argparse::SURFACE,
    &tcl_lib_ticklecharts::SURFACE,
    &tcl_lib_itcl::SURFACE,
    &tcl_lib_thread::SURFACE,
    &tcl_lib_tk::SURFACE,
    &tcl_lib_expect::SURFACE,
    &tcl_lib_bpf::SURFACE,
    &tcl_lib_irules::SURFACE,
    &tcl_lib_iapps::SURFACE,
    &tcl_lib_tmsh::SURFACE,
    &tcl_lib_spectcl::SURFACE,
    &tcl_lib_sslictcl::SURFACE,
];

/// Install [`SHIPPED`].
///
/// # Errors
///
/// [`InstallConflict`] when a different list is already installed.
pub fn install() -> Result<&'static SurfaceSet, InstallConflict> {
    tcl_registry::install(SHIPPED)
}

/// [`SHIPPED`] followed by `extra`, as an array of length `N`, which must be
/// `SHIPPED.len() + 1`. [`install_with!`] sizes and stores it.
///
/// # Panics
///
/// At compile time, when `N` is not `SHIPPED.len() + 1`.
#[must_use]
pub const fn with<const N: usize>(extra: &'static Surface) -> [&'static Surface; N] {
    assert!(N == SHIPPED.len() + 1, "N is SHIPPED.len() + 1");
    let mut surfaces = [extra; N];
    let mut index = 0;
    while index < SHIPPED.len() {
        surfaces[index] = SHIPPED[index];
        index += 1;
    }
    surfaces
}

/// Install [`SHIPPED`] plus one more surface, given as a `&'static Surface`
/// expression: `tcl_catalogue::install_with!(&tcl_spectcl::core_surfaces::JIM)`.
/// Evaluates to the `Result` of [`tcl_registry::install`]. Two call sites
/// naming the same surface install the same list.
#[macro_export]
macro_rules! install_with {
    ($extra:expr) => {{
        static SURFACES: [$crate::Entry; $crate::SHIPPED.len() + 1] = $crate::with($extra);
        $crate::install_list(&SURFACES)
    }};
}

/// One entry of an installed list, as [`install_with!`] names it.
#[doc(hidden)]
pub type Entry = &'static Surface;

#[doc(hidden)]
pub fn install_list(
    surfaces: &'static [&'static Surface],
) -> Result<&'static SurfaceSet, InstallConflict> {
    tcl_registry::install(surfaces)
}
