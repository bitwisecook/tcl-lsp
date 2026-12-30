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

import com.google.gson.Gson
import com.google.gson.JsonElement
import com.intellij.execution.ProgramRunnerUtil
import com.intellij.execution.RunManager
import com.intellij.execution.RunnerAndConfigurationSettings
import com.intellij.execution.configurations.ConfigurationTypeUtil
import com.intellij.execution.executors.DefaultRunExecutor
import com.intellij.icons.AllIcons
import com.intellij.openapi.Disposable
import com.intellij.openapi.actionSystem.ActionGroup
import com.intellij.openapi.actionSystem.AnAction
import com.intellij.openapi.actionSystem.AnActionEvent
import com.intellij.openapi.actionSystem.DefaultActionGroup
import com.intellij.openapi.application.ApplicationManager
import com.intellij.openapi.application.ModalityState
import com.intellij.openapi.components.Service
import com.intellij.openapi.components.service
import com.intellij.openapi.diagnostic.Logger
import com.intellij.openapi.editor.Document
import com.intellij.openapi.editor.event.DocumentEvent
import com.intellij.openapi.editor.event.DocumentListener
import com.intellij.openapi.editor.event.EditorFactoryEvent
import com.intellij.openapi.editor.event.EditorFactoryListener
import com.intellij.openapi.editor.impl.DocumentMarkupModel
import com.intellij.openapi.editor.markup.GutterIconRenderer
import com.intellij.openapi.editor.markup.HighlighterLayer
import com.intellij.openapi.editor.markup.RangeHighlighter
import com.intellij.openapi.fileEditor.FileDocumentManager
import com.intellij.openapi.project.Project
import com.intellij.openapi.util.Disposer
import com.intellij.openapi.util.Key
import com.intellij.openapi.vfs.VirtualFile
import com.intellij.platform.lsp.api.LspServer
import com.intellij.util.Alarm
import com.tcllsp.jetbrains.TclFileType
import com.tcllsp.jetbrains.awaitRunningTclLspServer
import org.eclipse.lsp4j.ExecuteCommandParams

private const val REFRESH_DELAY_MS = 400
private val LOG = Logger.getInstance("com.tcllsp.jetbrains.testing.TclTestGutter")

/** A test case of a document, with its lines from 0. */
internal data class ListedTest(val name: String, val startLine: Int, val endLine: Int)

/** The answer of `tcl-lsp.listTests`, as LSP4J's Gson hands it over. */
internal fun parseListedTests(answer: Any?): List<ListedTest> {
    val tests = (answer as? JsonElement ?: Gson().toJsonTree(answer)).takeIf { it.isJsonArray } ?: return emptyList()
    return tests.asJsonArray.map { it.asJsonObject }.map { test ->
        fun line(range: String, end: String) =
            test.getAsJsonObject(range).getAsJsonObject(end).get("line").asInt
        ListedTest(test.get("name").asString, line("selectionRange", "start"), line("range", "end"))
    }
}

/** Puts a run button beside each test of an open Tcl file. */
class TclTestEditorListener : EditorFactoryListener {
    override fun editorCreated(event: EditorFactoryEvent) {
        val editor = event.editor
        val project = editor.project ?: return
        val file = FileDocumentManager.getInstance().getFile(editor.document) ?: return
        if (file.isInLocalFileSystem && file.fileType is TclFileType) {
            project.service<TclTestGutter>().watch(editor.document, file)
        }
    }
}

/**
 * The tests of the open documents and their gutter icons.
 *
 * The icons are highlighters and not line markers, because Tcl has no PSI here:
 * the language server is what knows the tests.
 */
@Service(Service.Level.PROJECT)
class TclTestGutter(private val project: Project) : Disposable {
    private val alarm = Alarm(Alarm.ThreadToUse.POOLED_THREAD, this)

    private class Watch(val file: VirtualFile) {
        var tests: List<ListedTest> = emptyList()
        var icons: List<RangeHighlighter> = emptyList()
        var request: Runnable? = null
    }

    internal fun watch(document: Document, file: VirtualFile) {
        if (document.getUserData(WATCH)?.containsKey(project) == true) {
            return
        }
        val watch = Watch(file)
        val watches = document.getUserData(WATCH) ?: mutableMapOf<Project, Any>().also { document.putUserData(WATCH, it) }
        watches[project] = watch
        document.addDocumentListener(
            object : DocumentListener {
                override fun documentChanged(event: DocumentEvent) = schedule(document, watch)
            },
            this,
        )
        Disposer.register(this) { watches.remove(project) }
        schedule(document, watch)
    }

    /** The test on a line, from 0, of a document that is open. */
    internal fun testAt(document: Document, line: Int): ListedTest? =
        (document.getUserData(WATCH)?.get(project) as? Watch)
            ?.tests?.firstOrNull { line in it.startLine..it.endLine }

    private fun schedule(document: Document, watch: Watch) {
        synchronized(watch) {
            watch.request?.let(alarm::cancelRequest)
            watch.request = Runnable { refresh(document, watch) }.also { alarm.addRequest(it, REFRESH_DELAY_MS) }
        }
    }

    @Suppress("UnstableApiUsage")
    private fun refresh(document: Document, watch: Watch) {
        val stamp = document.modificationStamp
        val tests = try {
            val server = awaitRunningTclLspServer(project) ?: return
            val uri = server.descriptor.getFileUri(watch.file)
            parseListedTests(
                server.sendRequestSync(LspServer.DEFAULT_REQUEST_TIMEOUT_MS) {
                    it.workspaceService.executeCommand(ExecuteCommandParams("tcl-lsp.listTests", listOf(uri)))
                },
            )
        } catch (error: Exception) {
            LOG.info("The tests of ${watch.file.name} are not listed", error)
            return
        }
        ApplicationManager.getApplication().invokeLater(
            {
                if (document.modificationStamp == stamp && watch.file.isValid) {
                    show(document, watch, tests)
                }
            },
            ModalityState.any(),
            { project.isDisposed },
        )
    }

    private fun show(document: Document, watch: Watch, tests: List<ListedTest>) {
        val markup = DocumentMarkupModel.forDocument(document, project, true)
        watch.icons.forEach(markup::removeHighlighter)
        watch.tests = tests
        watch.icons = tests.filter { it.startLine < document.lineCount }.map { test ->
            markup.addLineHighlighter(null, test.startLine, HighlighterLayer.ADDITIONAL_SYNTAX).apply {
                gutterIconRenderer = RunTestIcon(project, watch.file, test.name)
            }
        }
    }

    override fun dispose() = Unit

    private companion object {
        /** One entry for each project, because two can show the same document. */
        val WATCH = Key.create<MutableMap<Project, Any>>("com.tcllsp.jetbrains.tests")
    }
}

private class RunTestIcon(
    private val project: Project,
    private val file: VirtualFile,
    private val name: String,
) : GutterIconRenderer() {
    override fun getIcon() = AllIcons.RunConfigurations.TestState.Run
    override fun getTooltipText() = "Run $name"
    override fun getAlignment() = Alignment.LEFT
    override fun isNavigateAction() = true
    override fun getClickAction(): AnAction = RunTestsAction(project, file, listOf(name), "Run '$name'")

    override fun getPopupMenuActions(): ActionGroup = DefaultActionGroup(
        clickAction,
        RunTestsAction(project, file, emptyList(), "Run '${file.name}'"),
    )

    override fun equals(other: Any?) =
        other is RunTestIcon && other.project == project && other.file == file && other.name == name

    override fun hashCode() = 31 * file.hashCode() + name.hashCode()
}

private class RunTestsAction(
    private val project: Project,
    private val file: VirtualFile,
    private val names: List<String>,
    text: String,
) : AnAction() {
    init {
        // The second argument keeps an underscore in a name from being a mnemonic.
        templatePresentation.setText(text, false)
        templatePresentation.icon = AllIcons.RunConfigurations.TestState.Run
    }

    override fun actionPerformed(event: AnActionEvent) {
        val settings = testSettings(project, file, names)
        ProgramRunnerUtil.executeConfiguration(settings, DefaultRunExecutor.getRunExecutorInstance())
    }
}

/** The saved configuration for these tests, or a new temporary one. */
private fun testSettings(
    project: Project,
    file: VirtualFile,
    names: List<String>,
): RunnerAndConfigurationSettings {
    val manager = RunManager.getInstance(project)
    val type = ConfigurationTypeUtil.findConfigurationType(TclTestConfigurationType::class.java)
    val saved = manager.getConfigurationSettingsList(type).firstOrNull {
        (it.configuration as? TclTestConfiguration)?.runs(file, names) == true
    }
    val settings = saved ?: manager.createConfiguration("", type.factory).also {
        (it.configuration as TclTestConfiguration).select(file, names)
        manager.setTemporaryConfiguration(it)
    }
    manager.selectedConfiguration = settings
    return settings
}

internal fun TclTestConfiguration.runs(file: VirtualFile, names: List<String>) =
    options.file == file.path && options.tests == names

internal fun TclTestConfiguration.select(file: VirtualFile, names: List<String>) {
    options.file = file.path
    options.tests = names.toMutableList()
    setGeneratedName()
}
