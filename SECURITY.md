# Security policy

paperlock reads files written by you and by tools you run (LaTeX sources, result files). It
never uses the network and has no telemetry.

Report vulnerabilities privately through
[GitHub security advisories](https://github.com/Amet13/paperlock/security/advisories/new).
Do not open a public issue. You should get a first reply within 7 days.

Parsers keep their input bounded, and paths named inside a project stay inside the
project folder.
