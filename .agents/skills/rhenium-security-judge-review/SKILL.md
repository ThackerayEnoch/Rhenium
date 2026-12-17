---
name: rhenium-security-judge-review
description: Review authentication, authorization, file handling, and the untrusted-code boundary before Rhenium judge changes or release.
---

# Rhenium Security and Judge Review

## Stop condition

Read the [judge release criteria](../../../docs/standards/security-and-testing.md) and [isolation review](../../../docs/audit/go-judge-isolation-review.md). Separate findings for the task under review from deployment approval. Inspect effective configuration for the target environment. A passing health check, a successful build or documentation alone cannot establish release readiness. Keep owner approval mandatory for Compose changes and release exceptions.

## Review checklist

- Identify public, authenticated, and policy-guarded routes; verify middleware is actually mounted and OpenAPI declares equivalent security.
- Check the judger's internal endpoints for application authentication and service identity; verify whether configured tokens are consumed and validated.
- Inspect Docker privileges, capabilities, namespaces, seccomp/LSM profiles, host devices, mounts, user IDs, image digest/provenance, and daemon access.
- Verify network ingress/egress and host port binding from an adversarial test, not only Compose intent.
- Bound CPU, memory, PIDs, wall time, output, disk, concurrency, and cleanup after timeout/cancellation.
- Test path traversal, symlinks, workspace/shared-volume escape, filesystem reads, network access, resource exhaustion, and sandbox escape.
- Record evidence and residual risk. Any unverified critical boundary is NO-GO for real untrusted-code production use.
