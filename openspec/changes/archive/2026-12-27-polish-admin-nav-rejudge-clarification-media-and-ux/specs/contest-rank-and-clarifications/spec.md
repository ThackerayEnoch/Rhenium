## ADDED Requirements

### Requirement: Clarification responses include optional author avatars

Clarification thread DTOs MUST expose the author's nullable `avatar_url`. Clarification message DTOs MUST expose the sender's nullable `sender_avatar_url`.

#### Scenario: Participants and staff see the authors' current avatars

- **WHEN** an authorized actor lists, creates, or reads clarification threads or replies to a thread
- **THEN** every returned thread and message includes the corresponding avatar URL or null when the account has no avatar

### Requirement: Clarification image uploads require contest access

`POST /api/contests/{id}/clarifications/images` MUST require authentication and apply the contest visibility rule. Full managers and collaborators MAY upload in any phase. Other users MUST be enrolled and the contest MUST be running. The server MUST recheck access inside the contest transaction.

#### Scenario: Eligible contest users upload an image

- **WHEN** a full manager or collaborator with contest access, or an enrolled participant in a running contest, submits a valid multipart image
- **THEN** the API validates the image using the existing contest upload rules, returns HTTP 201 with the existing contest image response, and the image URL uses `/api/uploads/contest/<uuid>.<extension>`

#### Scenario: The request is ineligible or supplies an invalid image

- **WHEN** an unenrolled non-manager requests an upload, an enrolled non-manager attempts an upload outside the running phase, or an eligible caller uploads invalid or spoofed image data
- **THEN** the API returns HTTP 403 for the enrollment or phase failure or HTTP 400 for the invalid image, and leaves no file for the rejected request

#### Scenario: Access is revoked during upload

- **WHEN** an initially eligible actor fails the authorization recheck or its transaction fails after the file is stored
- **THEN** the API rejects the request and removes the stored file
