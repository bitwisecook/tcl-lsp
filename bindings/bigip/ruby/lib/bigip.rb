# tcl-lsp — a language server and toolchain for Tcl
# Copyright (C) 2026 James Deucker (bitwisecook) <https://github.com/bitwisecook>
#
# This program is free software: you can redistribute it and/or modify
# it under the terms of the GNU Affero General Public License as published by
# the Free Software Foundation, either version 3 of the License, or
# (at your option) any later version.
#
# This program is distributed in the hope that it will be useful,
# but WITHOUT ANY WARRANTY; without even the implied warranty of
# MERCHANTABILITY or FITNESS FOR A PARTICULAR PURPOSE.  See the
# GNU Affero General Public License for more details.
#
# You should have received a copy of the GNU Affero General Public License
# along with this program.  If not, see <https://www.gnu.org/licenses/>.
#
# SPDX-License-Identifier: AGPL-3.0-or-later

require "json"
require "open3"

# Offline BIG-IP management operations.
module BigIP
  # A rejection returned by the versioned request protocol.
  class BindingError < StandardError
    # Machine-readable rejection code. The inherited message carries the diagnostic.
    attr_reader :code

    def initialize(code, message)
      @code = code
      super(message)
    end
  end

  # Calls the installed f5-query executable for an offline operation.
  class Client
    # Use an explicit executable path or f5-query from PATH.
    def initialize(executable: "f5-query")
      @executable = executable
    end

    # Returns the operation result with string keys. Raises BindingError for a
    # rejected operation and IOError for a subprocess failure.
    #
    #   client = BigIP::Client.new
    #   policy = client.invoke("monitor_policy", "/Common/tcp")
    #   puts policy.fetch("mode")
    def invoke(operation, input)
      payload = JSON.generate(version: 1, operation: operation, input: input)
      output, diagnostic, status = Open3.capture3(@executable, "binding", stdin_data: payload)
      raise IOError, diagnostic.strip unless status.success?

      envelope = JSON.parse(output)
      unless envelope.is_a?(Hash) && envelope["version"] == 1 &&
             envelope.key?("result") != envelope.key?("error")
        raise IOError, "invalid BIG-IP response envelope"
      end

      if (error = envelope["error"])
        raise BindingError.new(error.fetch("code"), error.fetch("message"))
      end

      envelope.fetch("result")
    end
  end
end
