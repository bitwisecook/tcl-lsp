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

package com.tcllsp.jetbrains.settings

import com.intellij.util.xmlb.XmlSerializer
import kotlin.test.Test
import kotlin.test.assertEquals
import kotlin.test.assertFalse

class TclLspSettingsTest {
    @Test
    fun sourceEncodingReachesTheServerByName() {
        val settings = TclLspSettings()
        assertEquals("auto", settings.toServerSettings()["sourceEncoding"])
        settings.sourceEncoding = "cp1252"
        assertEquals("cp1252", settings.toServerSettings()["sourceEncoding"])
    }

    @Test
    fun indexSettingsSendOnlyExplicitOverrides() {
        val settings = TclLspSettings()
        assertEquals(mapOf("maxFiles" to 2000), settings.toServerSettings()["workspaceScan"])

        settings.workspaceScanPersistIndex = false
        settings.workspaceScanCacheLimits = mapOf("maxWorkspaceMib" to 40, "maxLibraryMib" to 0)
        assertEquals(
            mapOf("maxFiles" to 2000, "persistIndex" to false, "cacheLimits" to mapOf("maxWorkspaceMib" to 40)),
            settings.toServerSettings()["workspaceScan"],
        )
    }

    @Test
    fun cacheLimitsRoundTripThroughPersistentState() {
        val settings = TclLspSettings().apply {
            workspaceScanPersistIndex = true
            workspaceScanCacheLimits = mapOf("maxLibraryDatabases" to 6, "maxPendingRows" to 800)
        }
        val element = XmlSerializer.serialize(settings)
        val restored = XmlSerializer.deserialize(element, TclLspSettings::class.java)
        assertEquals(settings.workspaceScanCacheLimits, restored.workspaceScanCacheLimits)
        assertEquals(settings.workspaceScanPersistIndex, restored.workspaceScanPersistIndex)
    }

    @Test
    fun unconfiguredSignatureSuppressionInheritsIni() {
        val settings = TclLspSettings().toServerSettings()

        assertFalse(settings.containsKey("signatureHelp"))
    }

    @Test
    fun configuredSignatureSuppressionPreservesExplicitEmptyAndCommands() {
        val settings = TclLspSettings()
        settings.signatureHelpDisabledCommands = " set, ::incr "
        assertEquals(
            mapOf("disabledCommands" to listOf("set", "::incr")),
            settings.toServerSettings()["signatureHelp"],
        )

        settings.signatureHelpDisabledCommands = ""
        assertEquals(
            mapOf("disabledCommands" to emptyList<String>()),
            settings.toServerSettings()["signatureHelp"],
        )
    }

    @Test
    fun signatureSuppressionOverrideCanReturnToIniInheritance() {
        val settings = TclLspSettings()
        settings.signatureHelpDisabledCommands = signatureHelpDisabledCommandsOverride(
            inheritFromIni = false,
            editorValue = "set,incr",
        )
        assertEquals(
            mapOf("disabledCommands" to listOf("set", "incr")),
            settings.toServerSettings()["signatureHelp"],
        )

        settings.signatureHelpDisabledCommands = signatureHelpDisabledCommandsOverride(
            inheritFromIni = true,
            editorValue = "",
        )
        assertFalse(settings.toServerSettings().containsKey("signatureHelp"))
        assertEquals(
            "",
            signatureHelpDisabledCommandsOverride(inheritFromIni = false, editorValue = ""),
            "an enabled empty override remains distinct from inherited null",
        )
    }
}
