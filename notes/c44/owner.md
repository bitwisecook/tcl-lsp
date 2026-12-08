# Standalone package completion

The current C88 candidate corrects release-specific frames for missing and wrong provides after a successful loader. It also matches the broader fixture in native TclVM. Standalone needs ordinary selected-loader and unknown-callback frames, plus handling for non-error abnormal completions.

The existing standalone `package_loader_error` owns the version-specific frame. Extract its append operation and call it for an ordinary selected-loader error, preserving the result, error state and return options. Withdraw a provided version created by that failed loader, leaving its registration and unrelated packages available. Append the distinct unknown callback frame in its error path and retain callback registrations and provisions. Pass through a pending exit before either operation. Verify explicit errorInfo, nested foreach, retry, and callback controls. Keep this narrow change independent of BADRESULT.

For BADRESULT, both boundaries must retain the actual return code and use the existing dialect diagnostic mapping. Pinned 8.4 and 8.5 say NONE and 8.6 onward gives TCL PACKAGE BADRESULT. In newer releases an explicit pending error return can carry its trace, and ancillary return options remain. Ordinary abnormal control should start a new error episode without stale trace. Reuse the existing error-stack and return-state helpers, settle at code ERROR and level zero, and preserve the distinction between a failed selected loader and a failed discovery callback. Validate pending exit and metadata with separate fixtures.

The old candidate no longer applies after C88. These are independent follow-ups based on Sol's source and pinned interpreter review. No Rust fix is claimed.
