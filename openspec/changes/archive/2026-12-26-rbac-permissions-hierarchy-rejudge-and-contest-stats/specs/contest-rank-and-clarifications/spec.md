## ADDED Requirements

### Requirement: Classic contest administration shows aggregate statistics and unread staff clarifications
The classic contest administration interface MUST use the existing authorized aggregate statistics and clarification list responses. Staff clarification badges MUST use the staff unread count for the selected contest.

#### Scenario: Problem editors use existing contest management reads
- **WHEN** a problem editor with the baseline contest grants opens another author's contest administration page
- **THEN** the existing contest management permission authorizes viewing aggregate statistics and staff clarification threads
- **AND** any nonzero staff unread badge reflects `admin_unread_count` from the selected contest's authorized clarification data and reflects the updated count after reading a thread
