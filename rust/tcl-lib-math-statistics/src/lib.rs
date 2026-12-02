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

//! Tcllib `math::statistics` command surface.

mod math_ext;
mod math_statistics_analyse_kruskal_wallis;
mod math_statistics_autocorr;
mod math_statistics_basic_stats;
mod math_statistics_control_rchart;
mod math_statistics_control_xbar;
mod math_statistics_corr;
mod math_statistics_crosscorr;
mod math_statistics_filter;
mod math_statistics_group_rank;
mod math_statistics_histogram;
mod math_statistics_histogram_alt;
mod math_statistics_interval_mean_stdev;
mod math_statistics_lillieforsfit;
mod math_statistics_linear_model;
mod math_statistics_linear_residuals;
mod math_statistics_map;
mod math_statistics_max;
mod math_statistics_mean;
mod math_statistics_mean_histogram_limits;
mod math_statistics_median;
mod math_statistics_min;
mod math_statistics_minmax_histogram_limits;
mod math_statistics_number;
mod math_statistics_print_2x2;
mod math_statistics_pstdev;
mod math_statistics_pvar;
mod math_statistics_quantiles;
mod math_statistics_samplescount;
mod math_statistics_spearman_rank;
mod math_statistics_spearman_rank_extended;
mod math_statistics_stdev;
mod math_statistics_t_test_mean;
mod math_statistics_test_2x2;
mod math_statistics_test_anova_f;
mod math_statistics_test_duckworth;
mod math_statistics_test_dunnett;
mod math_statistics_test_kruskal_wallis;
mod math_statistics_test_normal;
mod math_statistics_test_rchart;
mod math_statistics_test_tukey_range;
mod math_statistics_test_wilcoxon;
mod math_statistics_test_xbar;
mod math_statistics_var;
mod semantics;

use tcl_registry::model::TcllibModule;
use tcl_registry::{CommandSpec, HookTable, Placement, SpecCell, SpecSource, Surface};

static MODULE: TcllibModule = TcllibModule {
    package: "math::statistics",
    trains: &["1.6.1"],
    core_floor: Some("8.5"),
    evidence: "math/pkgIndex.tcl",
};

fn specs() -> Vec<CommandSpec> {
    let mut specs = vec![
        math_statistics_analyse_kruskal_wallis::spec(),
        math_statistics_autocorr::spec(),
        math_statistics_basic_stats::spec(),
        math_statistics_control_rchart::spec(),
        math_statistics_control_xbar::spec(),
        math_statistics_corr::spec(),
        math_statistics_crosscorr::spec(),
        math_statistics_filter::spec(),
        math_statistics_group_rank::spec(),
        math_statistics_histogram::spec(),
        math_statistics_histogram_alt::spec(),
        math_statistics_interval_mean_stdev::spec(),
        math_statistics_lillieforsfit::spec(),
        math_statistics_linear_model::spec(),
        math_statistics_linear_residuals::spec(),
        math_statistics_map::spec(),
        math_statistics_max::spec(),
        math_statistics_mean::spec(),
        math_statistics_mean_histogram_limits::spec(),
        math_statistics_median::spec(),
        math_statistics_min::spec(),
        math_statistics_minmax_histogram_limits::spec(),
        math_statistics_number::spec(),
        math_statistics_print_2x2::spec(),
        math_statistics_pstdev::spec(),
        math_statistics_pvar::spec(),
        math_statistics_quantiles::spec(),
        math_statistics_samplescount::spec(),
        math_statistics_spearman_rank::spec(),
        math_statistics_spearman_rank_extended::spec(),
        math_statistics_stdev::spec(),
        math_statistics_t_test_mean::spec(),
        math_statistics_test_2x2::spec(),
        math_statistics_test_anova_f::spec(),
        math_statistics_test_duckworth::spec(),
        math_statistics_test_dunnett::spec(),
        math_statistics_test_kruskal_wallis::spec(),
        math_statistics_test_normal::spec(),
        math_statistics_test_rchart::spec(),
        math_statistics_test_tukey_range::spec(),
        math_statistics_test_wilcoxon::spec(),
        math_statistics_test_xbar::spec(),
        math_statistics_var::spec(),
    ];
    specs.extend(math_ext::specs());

    for spec in &mut specs {
        spec.required_package.get_or_insert(MODULE.package);
        spec.surface
            .get_or_insert_with(|| MODULE.core_floor_surface());
    }
    specs
}

static HOOKS: HookTable = HookTable {
    library: Some(&MODULE),
    ..HookTable::EMPTY
};

/// Tcllib's `math::statistics` package.
pub static SURFACE: Surface = Surface {
    id: "tcllib:math::statistics",
    label: "math::statistics",
    blurb: "The Tcllib math::statistics package.",
    source_dir: "rust/tcl-lib-math-statistics/src",
    specs: SpecSource::Built(specs),
    placement: Placement::Base,
    views: &[],
    hooks: &HOOKS,
    document_grammar: None,
    in_universe: true,
    on_install: None,
    cell: SpecCell::new(),
};
