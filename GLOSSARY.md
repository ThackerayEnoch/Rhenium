# Rhenium

The Rhenium Online Judge platform domain language, starting with identity, access control, user profile, ranking, and security audit.

## Identity & Account

**User**:
A registered or administrator-provisioned person identified by a unique lowercase username. A **User** is never deleted; access is revoked by disabling the account or setting an expiration timestamp.
_Avoid_: Member, student account, user_info

**Password Initialization**:
The state indicating whether a **User** has replaced an administrator-supplied initial or reset password with their own password.
_Avoid_: `is_logged_in`, first login flag

**Registration Policy**:
The dynamic site-wide policy governing whether self-registration is open and whether a student number is mandatory during registration.
_Avoid_: Auth switch, signup config

**Public Profile**:
The strictly sanitized public view of a **User** (display identity, public biography fields, role badges, and **Global Ranking** statistics) containing no private contact, student number, or administrative status fields.
_Avoid_: User detail, `UserInfoVO`

**Global Ranking**:
The site-wide leaderboard ordering **Users** by distinct solved problems descending, total submissions ascending, and earliest last-solved timestamp ascending.
_Avoid_: Rating, CF rating, `user_record`

## Session & Security

**Session**:
A server-tracked authenticated login grant bound to one **User** at a time (single-login eviction) and delivered to browsers exclusively via an `HttpOnly` cookie, carrying the login IP and login timestamp for audit visibility.
_Avoid_: JWT, stateless token

**Login Guard**:
The pre-authentication rate and failure-lockout control that throttles excessive login attempts per client IP and temporarily locks repeated password failures per username.
_Avoid_: Captcha, slider verification

**IP Login Strategy**:
A per-**User** login access policy restricting allowed client network scope (private, public, or all) and per-IP-family mode (allow all, deny all, or **IP Whitelist Entry** matching), evaluated live against its expiration timestamp.
_Avoid_: IP filter, firewall rule

**IP Whitelist Entry**:
A canonical IPv4 or IPv6 CIDR block (with zero host bits) permitted for a **User** whose **IP Login Strategy** is in whitelist mode.
_Avoid_: Raw IP string

**Login Audit**:
An append-only record of every login attempt (succeeded, failed credentials, or blocked by **IP Login Strategy**) capturing client IP, user agent, outcome, and failure reason.
_Avoid_: Access log

**Operation Audit**:
An append-only administrative record capturing who performed a privileged write action, the target entity, summary, structured details, and client IP.
_Avoid_: System error log

## Access Control (RBAC)

**Role**:
A named authority group assigned to one or more **Users**; a **User** may hold multiple **Roles** simultaneously.
_Avoid_: Group, class

**System Role**:
One of the six built-in **Roles** (`sysadmin`, `admin`, `problem_editor`, `teacher`, `collaborator`, `user`) whose codes cannot be renamed or deleted.
_Avoid_: Built-in group

**Permission**:
A flat `module:action[:scope]` API authorization code bound to **Roles**; code-defined **Permissions** are immutable in code and never include UI menu trees.
_Avoid_: Menu permission, route tree
