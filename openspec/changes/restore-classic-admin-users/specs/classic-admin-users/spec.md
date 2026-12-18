# Spec Delta

## Purpose

Expose Rhenium account administration and audit services through the classic administration interface.

## ADDED Requirements

### Requirement: The classic administration shell presents authorized routes

The classic administration entry MUST link to an implemented page available to the current session. The sidebar and breadcrumb MUST follow implemented routes and use the existing session and backend authority.

#### Scenario: A guest opens a registered administration page
- **WHEN** a guest opens a registered administration path
- **THEN** login retains the requested destination
- **AND** a signed-in user without the required read or creation permission sees the forbidden surface

### Requirement: Administrative account actions respect existing authorization and credentials

The interface MUST allow authorized listing, creation, lifecycle changes and role actions using current contracts. Sensitive actions require confirmation and show server results.

#### Scenario: Bulk creation leaves passwords for the server to generate
- **WHEN** a permitted operator confirms a valid spreadsheet or generated account preview with passwords omitted
- **THEN** the server issues the credentials and the interface displays generated credentials only in the current success result

#### Scenario: A user can view the permission catalog
- **WHEN** an authorized reader opens the permission catalog
- **THEN** the interface shows the real permissions and does not expose catalog mutations

### Requirement: Audit and IP strategy pages use the existing scoped queries

The interface MUST expose login logs, online sessions, and per-user IP strategy through current permissions and paging. IP batches MUST present parsed results before submission.

#### Scenario: The IP strategy preview contains server errors
- **WHEN** batch parsing reports invalid rows
- **THEN** those rows display their validation errors and the operator can correct the input before confirming
