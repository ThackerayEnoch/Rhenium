# Security and Testing

## Judge boundary (release blocker)

The current Compose files use `privileged: true` for go-judge; the development infrastructure file publishes port 5050 without a loopback-only host binding. The current judger's compile handlers are placeholders, are unauthenticated at the application layer, and do not consume `GO_JUDGE_TOKEN`. This is not a safe untrusted-code execution boundary. Do not run real untrusted submissions in production until threat-model review and adversarial isolation tests pass.

Review at minimum: host/kernel and daemon boundary; capabilities and user namespaces; seccomp plus AppArmor/SELinux; host devices; read-only mounts and path containment; network ingress/egress; CPU, memory, PIDs, output, disk, deadlines and concurrency; service authentication; image digest/provenance; logs and secret exposure; escape and denial-of-service tests. A `healthy` container or an `internal: true` network alone is not proof of isolation.

## API security

- Make route access explicit: public, authenticated, or policy-guarded. Protect internal service endpoints independently of network placement.
- Current API runtime protects submission and admin-monitor groups, but generated OpenAPI does not declare those security requirements. This mismatch must be fixed before claiming contract parity.
- Cookie-based credentials require explicit SameSite/Secure/HttpOnly and CSRF analysis when login/session issuance is implemented. Do not assume Bearer-header protections apply to cookies.
- Avoid leaking internal errors, tokens, secrets, judge source, test data, or filesystem paths. Validate upload paths against traversal and symlink escape.

## Tests

Use unit tests for pure domain rules; router/middleware tests for status, envelope, auth, and routing; database integration tests for transaction, CAS, and idempotency; frontend tests for user-visible flows; and isolated adversarial tests for judge execution. State what is not yet tested. Passing build/type checks is not behavioral security evidence.
