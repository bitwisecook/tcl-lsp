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

package com.tcllsp.jetbrains.testing

import com.intellij.execution.configurations.ConfigurationFactory
import com.intellij.execution.configurations.ConfigurationTypeBase
import com.intellij.execution.configurations.LocatableConfigurationBase
import com.intellij.execution.configurations.LocatableRunConfigurationOptions
import com.intellij.execution.configurations.RunConfiguration
import com.intellij.execution.configurations.RuntimeConfigurationError
import com.intellij.execution.Executor
import com.intellij.execution.runners.ExecutionEnvironment
import com.intellij.openapi.components.BaseState
import com.intellij.openapi.fileChooser.FileChooserDescriptorFactory
import com.intellij.openapi.options.SettingsEditor
import com.intellij.openapi.project.Project
import com.intellij.openapi.ui.ComboBox
import com.intellij.openapi.ui.TextFieldWithBrowseButton
import com.intellij.ui.RawCommandLineEditor
import com.intellij.ui.components.JBTextField
import com.intellij.util.ui.FormBuilder
import com.tcllsp.jetbrains.TclIcons
import java.io.File
import javax.swing.JComponent

internal val TEST_SHELLS = listOf("tclsh", "tcltest", "wish", "tktest")

class TclTestConfigurationType : ConfigurationTypeBase(
    "TclTestRunConfiguration",
    "Tcl Test",
    "Runs the tcltest tests of a file",
    TclIcons.Tcl,
) {
    val factory = object : ConfigurationFactory(this) {
        override fun getId() = "Tcl Test"
        override fun createTemplateConfiguration(project: Project) = TclTestConfiguration(project, this)
        override fun getOptionsClass(): Class<out BaseState> = TclTestOptions::class.java
    }

    init {
        addFactory(factory)
    }
}

class TclTestOptions : LocatableRunConfigurationOptions() {
    var file by string()
    /** The tests to run, or none for the whole file. */
    var tests by list<String>()
    var shell by string(TEST_SHELLS.first())
    var shellPath by string()
    var workingDirectory by string()
    var tcltestOptions by string()
}

class TclTestConfiguration(project: Project, factory: ConfigurationFactory) :
    LocatableConfigurationBase<TclTestOptions>(project, factory, "Tcl Test") {

    public override fun getOptions(): TclTestOptions = super.getOptions() as TclTestOptions

    override fun getConfigurationEditor(): SettingsEditor<out RunConfiguration> = TclTestSettingsEditor()

    override fun checkConfiguration() {
        if (options.file.isNullOrBlank()) {
            throw RuntimeConfigurationError("Select a test file")
        }
        if (!File(options.file.orEmpty()).isFile) {
            throw RuntimeConfigurationError("The test file does not exist")
        }
    }

    override fun suggestedName(): String? {
        val file = options.file?.let { File(it).name } ?: return null
        return when (options.tests.size) {
            0 -> file
            1 -> options.tests.single()
            else -> "${options.tests.size} tests in $file"
        }
    }

    override fun getState(executor: Executor, environment: ExecutionEnvironment) =
        TclTestRunState(environment, this, options.tests.toList())
}

private class TclTestSettingsEditor : SettingsEditor<TclTestConfiguration>() {
    private val file = browse(FileChooserDescriptorFactory.singleFile())
    private val tests = JBTextField().apply { emptyText.text = "All tests, or a Tcl list of names" }
    private val shell = ComboBox(TEST_SHELLS.toTypedArray())
    private val shellPath = browse(FileChooserDescriptorFactory.singleFile())
    private val workingDirectory = browse(FileChooserDescriptorFactory.createSingleFolderDescriptor())
    private val tcltestOptions = RawCommandLineEditor()

    private fun browse(descriptor: com.intellij.openapi.fileChooser.FileChooserDescriptor) =
        TextFieldWithBrowseButton().apply { addBrowseFolderListener(null, descriptor) }

    override fun createEditor(): JComponent = FormBuilder.createFormBuilder()
        .addLabeledComponent("Test file:", file)
        .addLabeledComponent("Tests:", tests)
        .addLabeledComponent("Shell:", shell)
        .addTooltip("tcltest and tktest are the shells that Tcl and Tk build for their own suites.")
        .addLabeledComponent("Shell path:", shellPath)
        .addTooltip("Used in place of the shell above when it is set.")
        .addLabeledComponent("Working directory:", workingDirectory)
        .addLabeledComponent("tcltest options:", tcltestOptions)
        .panel

    override fun resetEditorFrom(configuration: TclTestConfiguration) {
        val options = configuration.options
        file.text = options.file.orEmpty()
        tests.text = joinTestNames(options.tests)
        shell.selectedItem = options.shell
        shellPath.text = options.shellPath.orEmpty()
        workingDirectory.text = options.workingDirectory.orEmpty()
        tcltestOptions.text = options.tcltestOptions.orEmpty()
    }

    override fun applyEditorTo(configuration: TclTestConfiguration) {
        val options = configuration.options
        options.file = file.text.trim()
        options.tests = splitTestNames(tests.text).toMutableList()
        options.shell = shell.selectedItem as String
        options.shellPath = shellPath.text.trim()
        options.workingDirectory = workingDirectory.text.trim()
        options.tcltestOptions = tcltestOptions.text.trim()
    }
}

/** The names in one field. A name with a space or a brace is put in braces. */
internal fun joinTestNames(names: List<String>): String =
    names.joinToString(" ") { if (it.isEmpty() || it.any { c -> c.isWhitespace() || c == '{' }) "{$it}" else it }

internal fun splitTestNames(text: String): List<String> = buildList {
    var position = 0
    while (position < text.length) {
        if (text[position].isWhitespace()) {
            position++
            continue
        }
        if (text[position] != '{') {
            val end = (position..text.length).first { it == text.length || text[it].isWhitespace() }
            add(text.substring(position, end))
            position = end
            continue
        }
        var depth = 0
        val end = (position until text.length).firstOrNull {
            if (text[it] == '{') depth++ else if (text[it] == '}') depth--
            depth == 0
        } ?: text.length
        add(text.substring(position + 1, end))
        position = end + 1
    }
}
