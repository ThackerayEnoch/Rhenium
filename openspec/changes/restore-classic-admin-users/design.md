# Design

## Scope and review

The user approved the four V08 batches and the V08A adjustments in chat. V08A covers the shared shell and the seven account administration routes in the route map. Ship later domains in separate reviewed changes.

## Source and integration

- Migrate mounted `src/admin/views/AdminLayout.vue`, `src/admin/components/AdminAside.vue`, `AppMenuItem.vue`, and `BreadcrumbNav.vue` into classic. Keep the fixed 15% sidebar, sticky breadcrumb, inner scrolling outlet and recursive menu. Connect the legacy brand container to the existing school emblem and site root. Replace the V07 front menu reserve with the old Management item for sessions holding at least one implemented page's permission. Preserve the reserve when no page is available. Use the first accessible implemented sidebar leaf as the destination until the dashboard is available.
- Migrate mounted `UserList.vue`, `UserImport.vue`, `UserGenerate.vue`, `UserIPWhitelist.vue`, `UserIPImportBatch.vue`, `OnlineUsers.vue`, `LoginLog.vue`, `PermManage.vue`, `RoleManage.vue`, `UserRoleManage.vue` and `PermItem.vue`, with each existing view's controls and order. Map the combined import/generation, combined per-user IP and batch import, and combined role routes to the approved URL map. Preserve the applicable original sidebar items by selecting their original content via a query parameter on each combined route.
- Authorize by A84 claims for presentation and navigation. Match exact or prefixed checks to each mounted handler. Guest requests use login return and signed-in denied requests use the existing forbidden route. The backend validates resource and hierarchy, performs writes and revokes affected sessions. Separate branch permissions for catalog, members, permission bindings and mutation.
- `UserList.vue:158–187,200–217` uses an explicit strong password for reset and all selected role IDs for assignment. `UserImport.vue:77–125,234–251` retains local spreadsheet preview, combines the generation form and sends typed A52 JSON. Display only response-generated passwords in the transient successful result. Remove the legacy credential export and client-side password generation. Keep batch rejection atomic as reported by the server.
- `UserIPWhitelist.vue` uses the per-user A54 read and edit. Search available users through A51 for authorized staff or accept a user ID. `UserIPImportBatch.vue` previews the A12 response before A11 applies it. `LoginLog.vue:54,84–85` uses the cursor, displays available IP information and exports only loaded rows.
- `PermItem.vue:4–48` keeps the original data table, search and detail dialog on the A29 catalog. A41 role lists are separate from A42/A43 role permissions and members. Display real flat permission codes in the old authorization area. Role members are a read surface and role assignment begins from a user row.

## Comparison decisions confirmed during implementation

- `OnlineUsers.vue:17–25,57,74–86` preserves the missing administrator total and nickname cell positions and the height of the old progress track. Render real role codes and remaining session time.
- `AppMenuItem.vue` retains the legacy submenu anchors and adds Enter and Space activation.

## Verification

Use equivalent test data and actors on both frontends. Verify the navigation before the pages, including desktop, the classic breakpoint edges, and mobile. Capture legacy and updated screenshots with selector and geometry results. Protect locally staged and generated credentials, confirm sensitive operations, and distinguish server denials and validation from unknown transport outcomes. Test authenticated, anonymous, scoped, write-only where appropriate, and expired sessions. Keep all backend contracts generated and run the existing quality gates.
