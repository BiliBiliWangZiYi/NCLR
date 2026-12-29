# Unresolved runtime compatibility warnings

None in the latest full 97-package retest after integration with main: 97/97 passed loading and registration with 0 disabled incompatible import and 0 unavailable guest export warnings.

Historical SDK snapshots emitted the complete generated hook table as guest exports, including hooks removed or reshaped by the current boundary. calls::is_legacy_unsupported_export recognizes those exact historical interface names and retires non-current export hashes silently, preserving the previous disabled runtime behavior without noisy per-module warnings. Current-boundary hashes are never retired.
