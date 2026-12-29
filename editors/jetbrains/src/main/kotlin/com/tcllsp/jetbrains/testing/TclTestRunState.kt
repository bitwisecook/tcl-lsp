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

import com.intellij.execution.DefaultExecutionResult
import com.intellij.execution.ExecutionResult
import com.intellij.execution.Executor
import com.intellij.execution.Location
import com.intellij.execution.PsiLocation
import com.intellij.execution.configurations.CommandLineState
import com.intellij.execution.configurations.GeneralCommandLine
import com.intellij.execution.configurations.RunProfileState
import com.intellij.execution.process.OSProcessHandler
import com.intellij.execution.process.ProcessHandler
import com.intellij.execution.process.ProcessOutputTypes
import com.intellij.execution.process.ProcessTerminatedListener
import com.intellij.execution.runners.ExecutionEnvironment
import com.intellij.execution.runners.ProgramRunner
import com.intellij.execution.testframework.TestConsoleProperties
import com.intellij.execution.testframework.actions.AbstractRerunFailedTestsAction
import com.intellij.execution.testframework.sm.SMCustomMessagesParsing
import com.intellij.execution.testframework.sm.SMTestRunnerConnectionUtil
import com.intellij.execution.testframework.sm.runner.OutputToGeneralTestEventsConverter
import com.intellij.execution.testframework.sm.runner.SMTRunnerConsoleProperties
import com.intellij.execution.testframework.sm.runner.SMTestLocator
import com.intellij.execution.ui.ConsoleView
import com.intellij.openapi.fileEditor.OpenFileDescriptor
import com.intellij.openapi.project.Project
import com.intellij.openapi.util.Key
import com.intellij.openapi.vfs.LocalFileSystem
import com.intellij.psi.PsiFile
import com.intellij.psi.PsiManager
import com.intellij.psi.search.GlobalSearchScope
import com.intellij.util.concurrency.AppExecutorUtil
import com.intellij.util.execution.ParametersListUtil
import com.tcllsp.jetbrains.TclLspServerDescriptor
import java.io.File
import java.io.IOException
import java.util.concurrent.TimeUnit
import jetbrains.buildServer.messages.serviceMessages.ServiceMessageVisitor

private const val FRAMEWORK = "tcltest"

/** A runner that ignores its closed input is killed after this time. */
private const val STOP_GRACE_MS = 3_000L

/** Runs `tcl-lsp-server --tcltest`: the plugin ships that binary, and not `tcl`. */
class TclTestRunState(
    environment: ExecutionEnvironment,
    private val configuration: TclTestConfiguration,
    private val tests: List<String>,
) : CommandLineState(environment) {

    override fun startProcess(): ProcessHandler {
        val handler = TclTestProcessHandler(commandLine())
        ProcessTerminatedListener.attach(handler)
        return handler
    }

    private fun commandLine(): GeneralCommandLine {
        val options = configuration.options
        val file = options.file.orEmpty()
        val directory = options.workingDirectory?.takeIf { it.isNotBlank() } ?: File(file).parent
        val arguments = runnerArguments(
            file = file,
            workingDirectory = directory,
            names = tests,
            shell = options.shell ?: TEST_SHELLS.first(),
            shellPath = options.shellPath.orEmpty(),
            tcltestOptions = ParametersListUtil.parse(options.tcltestOptions.orEmpty()),
        )
        return TclLspServerDescriptor(environment.project).createCommandLine()
            .withParameters(arguments)
            .withWorkDirectory(directory)
    }

    override fun execute(executor: Executor, runner: ProgramRunner<*>): ExecutionResult {
        val handler = startProcess()
        val properties = TclTestConsoleProperties(configuration, executor)
        val console = SMTestRunnerConnectionUtil.createAndAttachConsole(FRAMEWORK, handler, properties)
        return DefaultExecutionResult(console, handler).apply {
            setRestartActions(properties.createRerunFailedTestsAction(console))
        }
    }
}

/**
 * Closes the runner's input to stop it. The runner then stops its Tcl shell,
 * which would go on without its parent if the runner were killed first.
 */
private class TclTestProcessHandler(commandLine: GeneralCommandLine) : OSProcessHandler(commandLine) {
    override fun destroyProcessImpl() {
        try {
            process.outputStream.close()
        } catch (_: IOException) {
            // The runner has ended already.
        }
        AppExecutorUtil.getAppScheduledExecutorService().schedule(
            { if (process.isAlive) super.destroyProcessImpl() },
            STOP_GRACE_MS,
            TimeUnit.MILLISECONDS,
        )
    }
}

private class TclTestConsoleProperties(
    private val configuration: TclTestConfiguration,
    executor: Executor,
) : SMTRunnerConsoleProperties(configuration, FRAMEWORK, executor), SMCustomMessagesParsing {

    override fun createTestEventsConverter(
        testFrameworkName: String,
        consoleProperties: TestConsoleProperties,
    ): OutputToGeneralTestEventsConverter = TclTestEventsConverter(testFrameworkName, consoleProperties)

    override fun getTestLocator(): SMTestLocator = TclTestLocator

    override fun createRerunFailedTestsAction(consoleView: ConsoleView): AbstractRerunFailedTestsAction? {
        val view = consoleView as? com.intellij.execution.testframework.sm.runner.ui.SMTRunnerConsoleView
            ?: return null
        return RerunFailed(view, configuration).apply {
            init(this@TclTestConsoleProperties)
            setModelProvider { view.resultsViewer }
        }
    }
}

private class RerunFailed(
    console: com.intellij.execution.testframework.sm.runner.ui.SMTRunnerConsoleView,
    private val configuration: TclTestConfiguration,
) : AbstractRerunFailedTestsAction(console) {
    override fun getRunProfile(environment: ExecutionEnvironment): MyRunProfile {
        val names = getFailedTests(configuration.project).filter { it.isLeaf }.map { it.name }.distinct()
        return object : MyRunProfile(configuration) {
            override fun getState(executor: Executor, environment: ExecutionEnvironment): RunProfileState =
                TclTestRunState(environment, configuration, names)
        }
    }
}

private class TclTestEventsConverter(framework: String, properties: TestConsoleProperties) :
    OutputToGeneralTestEventsConverter(framework, properties) {
    private val events = RunnerEventConverter()

    override fun processServiceMessages(
        text: String,
        outputType: Key<*>,
        visitor: ServiceMessageVisitor,
    ): Boolean {
        if (outputType != ProcessOutputTypes.STDOUT) {
            return super.processServiceMessages(text, outputType, visitor)
        }
        val outputs = events.convert(text.trim()) ?: return super.processServiceMessages(text, outputType, visitor)
        for (output in outputs) {
            when (output) {
                is RunnerOutput.Message -> super.processServiceMessages(output.text, outputType, visitor)
                is RunnerOutput.Text -> {
                    val type = if (output.isError) ProcessOutputTypes.STDERR else outputType
                    processor?.onUncapturedOutput(output.text, type)
                }
            }
        }
        return true
    }
}

internal object TclTestLocator : SMTestLocator {
    override fun getLocation(
        protocol: String,
        path: String,
        project: Project,
        scope: GlobalSearchScope,
    ): List<Location<*>> {
        if (protocol != TEST_LOCATION_PROTOCOL) {
            return emptyList()
        }
        val (name, line) = parseLocation(path)
        val file = LocalFileSystem.getInstance().findFileByPath(name.replace('\\', '/')) ?: return emptyList()
        val psi = PsiManager.getInstance(project).findFile(file) ?: return emptyList()
        return listOf(object : PsiLocation<PsiFile>(project, psi) {
            override fun getOpenFileDescriptor() = OpenFileDescriptor(project, file, line - 1, 0)
        })
    }
}
