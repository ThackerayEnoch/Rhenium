# Proposal

## Why

The existing issue tracker has no classic pages. V07 restores the legacy feedback flow and connects it to Rhenium's current visibility, moderation, and media APIs.

## What Changes

- Restore the legacy feedback entry in MegaMenu and directly migrate the list, creation, and detail views.
- Connect filtering, paging, creation, comments, authorized editing, moderation, and inline image uploads.
- Preserve the existing session and API boundaries. Private messages, groups, generic attachments, nested comments, and V08 administration remain outside this batch.

## Capabilities

### New Capabilities

- `classic-issue-feedback` covers issue discovery, contribution, and authorized moderation through the classic frontend.

### Modified Capabilities

## Impact

Changes the frontend theme and issue feature. Uses the existing issue-tracker, media-uploads, account, and tag endpoints with their generated bindings.
