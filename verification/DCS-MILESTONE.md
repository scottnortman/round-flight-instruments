# DCS read-only transport milestone

Date: November 18, 2026. Branch: `feature/dcs-integration`, based on v0.2.0.

Implemented an independently authored Lua export, bounded loopback UDP provider,
and `instrument-connector --dcs ADDRESS --sixpack` developer path. Released
firmware and the test.13 Windows installer remain unchanged.

## Observed checks

- 304 Rust workspace/all-target tests with the MSFS feature passed. Seven new
  provider tests cover SI conversion, transport age, absent cockpit quantities,
  malformed/old/future/range-invalid packets, pause/missing values, duplicates,
  ordering, frozen model time, aircraft/mission change and real UDP reception.
- Strict workspace/all-target MSFS Clippy passed with `-D warnings`.
- 29 Python tests passed against freshly built native executables. Includes the
  existing 20 regression checks, three new real UDP -> native connector ->
  desktop T2 receiver checks, and six Lua exporter tests.
- Lua tests execute the real script in Lua 5.1 using an isolated development
  `lupa` runtime installed under ignored `tmp/dcs-lua-runtime`. They verify
  hook chaining/idempotent loading, raw SI output, pause/resume, ownship export
  restrictions, aircraft/model restart, stop/close, bounded sends and hook errors.
- The desktop receiver observed valid 100-KIAS and 1000-ft/min conversions.
  Unsupported cockpit fields remained absent (T2 complete snapshots clear them).
  Old datagrams did not become valid readings, and writeback was rejected before
  any device was opened.

Logs: local `artifacts/dcs-workspace-tests.log`, `dcs-clippy.log`,
`dcs-python-tests.log` and `dcs-lua-export-tests.log`.

## Not yet qualified

No DCS simulator or board was driven during these checks. No Export.lua was
installed or overwritten. The first aircraft has not been selected by the user.
Generic native pitch/bank signs and cockpit-unit comparisons need live testing.
Indicated/pressure altitude, cockpit QNH, turn and slip are deliberately missing
until aircraft-specific bindings are verified. No DCS writeback, live profile
activation, tray simulator selector or packaged DCS installer is included.

See `docs/DCS-INTEGRATION.md` for install/run instructions and remaining work.
