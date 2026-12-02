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

use tcl_registry::prelude::*;

/// The `mapproj` package.

const MAPPROJ_CMDS: &[Row] = &[
    (
        "mapproj::toPlateCarree",
        Arity::exact(4),
        &["mapproj::toPlateCarree lambda_0 phi_0 lambda phi"],
        "Converts to the plate carre (cylindrical equidistant) projection.",
    ),
    (
        "mapproj::fromPlateCarree",
        Arity::exact(4),
        &["mapproj::fromPlateCarree lambda_0 phi_0 x y"],
        "Converts from the plate carre (cylindrical equidistant) projection.",
    ),
    (
        "mapproj::toCylindricalEqualArea",
        Arity::exact(4),
        &["mapproj::toCylindricalEqualArea lambda_0 phi_0 lambda phi"],
        "Converts to the cylindrical equal-area projection.",
    ),
    (
        "mapproj::fromCylindricalEqualArea",
        Arity::exact(4),
        &["mapproj::fromCylindricalEqualArea lambda_0 phi_0 x y"],
        "Converts from the cylindrical equal-area projection.",
    ),
    (
        "mapproj::toMercator",
        Arity::exact(4),
        &["mapproj::toMercator lambda_0 phi_0 lambda phi"],
        "Converts to the Mercator (cylindrical conformal) projection.",
    ),
    (
        "mapproj::fromMercator",
        Arity::exact(4),
        &["mapproj::fromMercator lambda_0 phi_0 x y"],
        "Converts from the Mercator (cylindrical conformal) projection.",
    ),
    (
        "mapproj::toMillerCylindrical",
        Arity::exact(3),
        &["mapproj::toMillerCylindrical lambda_0 lambda phi"],
        "Converts to the Miller Cylindrical projection.",
    ),
    (
        "mapproj::fromMillerCylindrical",
        Arity::exact(3),
        &["mapproj::fromMillerCylindrical lambda_0 x y"],
        "Converts from the Miller Cylindrical projection.",
    ),
    (
        "mapproj::toSinusoidal",
        Arity::exact(4),
        &["mapproj::toSinusoidal lambda_0 phi_0 lambda phi"],
        "Converts to the sinusoidal (Sanson-Flamsteed) projection.",
    ),
    (
        "mapproj::fromSinusoidal",
        Arity::exact(4),
        &["mapproj::fromSinusoidal lambda_0 phi_0 x y"],
        "Converts from the sinusoidal (Sanson-Flamsteed) projection.",
    ),
    (
        "mapproj::toMollweide",
        Arity::exact(3),
        &["mapproj::toMollweide lambda_0 lambda phi"],
        "Converts to the Mollweide projection.",
    ),
    (
        "mapproj::fromMollweide",
        Arity::exact(3),
        &["mapproj::fromMollweide lambda_0 x y"],
        "Converts from the Mollweide projection.",
    ),
    (
        "mapproj::toEckertIV",
        Arity::exact(3),
        &["mapproj::toEckertIV lambda_0 lambda phi"],
        "Converts to the Eckert IV projection.",
    ),
    (
        "mapproj::fromEckertIV",
        Arity::exact(3),
        &["mapproj::fromEckertIV lambda_0 x y"],
        "Converts from the Eckert IV projection.",
    ),
    (
        "mapproj::toEckertVI",
        Arity::exact(3),
        &["mapproj::toEckertVI lambda_0 lambda phi"],
        "Converts to the Eckert VI projection.",
    ),
    (
        "mapproj::fromEckertVI",
        Arity::exact(3),
        &["mapproj::fromEckertVI lambda_0 x y"],
        "Converts from the Eckert VI projection.",
    ),
    (
        "mapproj::toRobinson",
        Arity::exact(3),
        &["mapproj::toRobinson lambda_0 lambda phi"],
        "Converts to the Robinson projection.",
    ),
    (
        "mapproj::fromRobinson",
        Arity::exact(3),
        &["mapproj::fromRobinson lambda_0 x y"],
        "Converts from the Robinson projection.",
    ),
    (
        "mapproj::toCassini",
        Arity::exact(4),
        &["mapproj::toCassini lambda_0 phi_0 lambda phi"],
        "Converts to the Cassini (transverse cylindrical equidistant) projection.",
    ),
    (
        "mapproj::fromCassini",
        Arity::exact(4),
        &["mapproj::fromCassini lambda_0 phi_0 x y"],
        "Converts from the Cassini (transverse cylindrical equidistant) projection.",
    ),
    (
        "mapproj::toPeirceQuincuncial",
        Arity::exact(3),
        &["mapproj::toPeirceQuincuncial lambda_0 lambda phi"],
        "Converts to the Peirce Quincuncial Projection.",
    ),
    (
        "mapproj::fromPeirceQuincuncial",
        Arity::exact(3),
        &["mapproj::fromPeirceQuincuncial lambda_0 x y"],
        "Converts from the Peirce Quincuncial Projection.",
    ),
    (
        "mapproj::toOrthographic",
        Arity::exact(4),
        &["mapproj::toOrthographic lambda_0 phi_0 lambda phi"],
        "Converts to the orthographic projection.",
    ),
    (
        "mapproj::fromOrthographic",
        Arity::exact(4),
        &["mapproj::fromOrthographic lambda_0 phi_0 x y"],
        "Converts from the orthographic projection.",
    ),
    (
        "mapproj::toStereographic",
        Arity::exact(4),
        &["mapproj::toStereographic lambda_0 phi_0 lambda phi"],
        "Converts to the stereographic (azimuthal conformal) projection.",
    ),
    (
        "mapproj::fromStereographic",
        Arity::exact(4),
        &["mapproj::fromStereographic lambda_0 phi_0 x y"],
        "Converts from the stereographic (azimuthal conformal) projection.",
    ),
    (
        "mapproj::toGnomonic",
        Arity::exact(4),
        &["mapproj::toGnomonic lambda_0 phi_0 lambda phi"],
        "Converts to the gnomonic projection.",
    ),
    (
        "mapproj::fromGnomonic",
        Arity::exact(4),
        &["mapproj::fromGnomonic lambda_0 phi_0 x y"],
        "Converts from the gnomonic projection.",
    ),
    (
        "mapproj::toAzimuthalEquidistant",
        Arity::exact(4),
        &["mapproj::toAzimuthalEquidistant lambda_0 phi_0 lambda phi"],
        "Converts to the azimuthal equidistant projection.",
    ),
    (
        "mapproj::fromAzimuthalEquidistant",
        Arity::exact(4),
        &["mapproj::fromAzimuthalEquidistant lambda_0 phi_0 x y"],
        "Converts from the azimuthal equidistant projection.",
    ),
    (
        "mapproj::toLambertAzimuthalEqualArea",
        Arity::exact(4),
        &["mapproj::toLambertAzimuthalEqualArea lambda_0 phi_0 lambda phi"],
        "Converts to the Lambert azimuthal equal-area projection.",
    ),
    (
        "mapproj::fromLambertAzimuthalEqualArea",
        Arity::exact(4),
        &["mapproj::fromLambertAzimuthalEqualArea lambda_0 phi_0 x y"],
        "Converts from the Lambert azimuthal equal-area projection.",
    ),
    (
        "mapproj::toHammer",
        Arity::exact(3),
        &["mapproj::toHammer lambda_0 lambda phi"],
        "Converts to the Hammer projection.",
    ),
    (
        "mapproj::fromHammer",
        Arity::exact(3),
        &["mapproj::fromHammer lambda_0 x y"],
        "Converts from the Hammer projection.",
    ),
    (
        "mapproj::toConicEquidistant",
        Arity::exact(6),
        &["mapproj::toConicEquidistant lambda_0 phi_0 phi_1 phi_2 lambda phi"],
        "Converts to the conic equidistant projection.",
    ),
    (
        "mapproj::fromConicEquidistant",
        Arity::exact(6),
        &["mapproj::fromConicEquidistant lambda_0 phi_0 phi_1 phi_2 x y"],
        "Converts from the conic equidistant projection.",
    ),
    (
        "mapproj::toAlbersEqualAreaConic",
        Arity::exact(6),
        &["mapproj::toAlbersEqualAreaConic lambda_0 phi_0 phi_1 phi_2 lambda phi"],
        "Converts to the Albers equal-area conic projection.",
    ),
    (
        "mapproj::fromAlbersEqualAreaConic",
        Arity::exact(6),
        &["mapproj::fromAlbersEqualAreaConic lambda_0 phi_0 phi_1 phi_2 x y"],
        "Converts from the Albers equal-area conic projection.",
    ),
    (
        "mapproj::toLambertConformalConic",
        Arity::exact(6),
        &["mapproj::toLambertConformalConic lambda_0 phi_0 phi_1 phi_2 lambda phi"],
        "Converts to the Lambert conformal conic projection.",
    ),
    (
        "mapproj::fromLambertConformalConic",
        Arity::exact(6),
        &["mapproj::fromLambertConformalConic lambda_0 phi_0 phi_1 phi_2 x y"],
        "Converts from the Lambert conformal conic projection.",
    ),
    (
        "mapproj::toLambertCylindricalEqualArea",
        Arity::exact(4),
        &["mapproj::toLambertCylindricalEqualArea lambda_0 phi_0 lambda phi"],
        "Converts to the Lambert cylindrical equal area projection.",
    ),
    (
        "mapproj::fromLambertCylindricalEqualArea",
        Arity::exact(4),
        &["mapproj::fromLambertCylindricalEqualArea lambda_0 phi_0 x y"],
        "Converts from the Lambert cylindrical equal area projection.",
    ),
    (
        "mapproj::toBehrmann",
        Arity::exact(4),
        &["mapproj::toBehrmann lambda_0 phi_0 lambda phi"],
        "Converts to the Behrmann cylindrical equal area projection.",
    ),
    (
        "mapproj::fromBehrmann",
        Arity::exact(4),
        &["mapproj::fromBehrmann lambda_0 phi_0 x y"],
        "Converts from the Behrmann cylindrical equal area projection.",
    ),
    (
        "mapproj::toTrystanEdwards",
        Arity::exact(4),
        &["mapproj::toTrystanEdwards lambda_0 phi_0 lambda phi"],
        "Converts to the Trystan Edwards cylindrical equal area projection.",
    ),
    (
        "mapproj::fromTrystanEdwards",
        Arity::exact(4),
        &["mapproj::fromTrystanEdwards lambda_0 phi_0 x y"],
        "Converts from the Trystan Edwards cylindrical equal area projection.",
    ),
    (
        "mapproj::toHoboDyer",
        Arity::exact(4),
        &["mapproj::toHoboDyer lambda_0 phi_0 lambda phi"],
        "Converts to the Hobo-Dyer cylindrical equal area projection.",
    ),
    (
        "mapproj::fromHoboDyer",
        Arity::exact(4),
        &["mapproj::fromHoboDyer lambda_0 phi_0 x y"],
        "Converts from the Hobo-Dyer cylindrical equal area projection.",
    ),
    (
        "mapproj::toGallPeters",
        Arity::exact(4),
        &["mapproj::toGallPeters lambda_0 phi_0 lambda phi"],
        "Converts to the Gall-Peters cylindrical equal area projection.",
    ),
    (
        "mapproj::fromGallPeters",
        Arity::exact(4),
        &["mapproj::fromGallPeters lambda_0 phi_0 x y"],
        "Converts from the Gall-Peters cylindrical equal area projection.",
    ),
    (
        "mapproj::toBalthasart",
        Arity::exact(4),
        &["mapproj::toBalthasart lambda_0 phi_0 lambda phi"],
        "Converts to the Balthasart cylindrical equal area projection.",
    ),
    (
        "mapproj::fromBalthasart",
        Arity::exact(4),
        &["mapproj::fromBalthasart lambda_0 phi_0 x y"],
        "Converts from the Balthasart cylindrical equal area projection.",
    ),
];

/// Build (non-pure) command specs for a package from its table.

fn rows(pkg: &'static str, table: &'static [Row]) -> Vec<CommandSpec> {
    table
        .iter()
        .map(|&(name, arity, synopsis, summary)| CommandSpec {
            name,
            arity,
            hover: Some(HoverSnippet::brief(summary, synopsis, "tcllib package")),
            tcllib_package: Some(pkg),
            required_package: Some(pkg),
            ..CommandSpec::DEFAULT
        })
        .collect()
}

/// A row in a package command table: name, arity, synopsis, and summary.

type Row = (&'static str, Arity, &'static [&'static str], &'static str);

pub fn specs() -> Vec<CommandSpec> {
    let mut specs = Vec::new();
    specs.extend(rows("mapproj", MAPPROJ_CMDS));
    specs
}
