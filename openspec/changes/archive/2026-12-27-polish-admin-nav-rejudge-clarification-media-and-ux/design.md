## Context

Item 63 was approved in Owner room message `e9137007-fa30-40c3-930e-e81514b5dbc1`. This Level 3 change spans the public HTTP contract, authorization, and legacy login. The uploaded image uses the existing contest storage category and public media URL.

## Decisions

- Reuse the existing empty-response branch in rejudge. Target selection and the scope recheck precede the zero-count audit and commit. A zero-row batch does not reach statistics or dispatch.
- Project the existing nullable `user_account.avatar_url` through the same left joins and DTOs used for list, create, detail, and reply. Existing records with no avatar serialize a null URL.
- Mount the image route in the authenticated image-upload tier, with the existing multipart body and file size limits. Check contest visibility and upload eligibility before storing the image. Recheck both after locking the contest and refreshing the actor in a transaction. Keep the request's authorization snapshot in the upload task so session revocation is checked and cleanup runs even if the request ends while the transaction is pending. Full managers and collaborators can upload in any phase. Other actors must be enrolled and the contest must be running. Reuse the admin contest image parser and storage validation, and remove the file if the transaction, including its authorization check or commit, fails.
- Keep legacy file access fail-closed. Log stable diagnostic reasons and, for the cookie, a missing, duplicate, or invalid classification. Logs exclude cookie values, session bytes, file paths, and account credentials. Apply the existing service-unavailable error only when opening a session file yields permission denied, in addition to existing directory and MySQL availability errors.
- Use `notice:manage` for the Classic notices administration route. The navigation entry resolves from the routes available to the session.

## Risks and rollback

A phase or enrollment change while a file is being uploaded can cause the transaction to reject it. The rejection removes the stored image through the existing storage helper. Files returned by successful uploads follow the current contest media lifecycle. Rolling back the API and matching generated clients restores the previous HTTP behavior without a database migration. Existing valid contest image files remain readable under their UUID URLs.

## Verification

Check Rust formatting and locked Clippy, crate tests, private PostgreSQL 18.3 integration tests, OpenAPI generation and comparison, and strict active and archived OpenSpec validation. Rejudge tests verify row and audit outcomes. Clarification tests exercise successful and rejected multipart requests and verify on-disk file counts. Legacy tests exercise missing and unreadable session files under a non-root user. Classic checks belong to the frontend implementation.
