# 8 Standard Semantic Families & Agent Kernel Primitives

Ironside uses the **Semantic Tree** as the single semantic source of truth for cross-platform surfaces and AI Agent perception (defined in `crates/core/src/semantic/` and `crates/core/src/agent/`).

## 1. The 8 Standard Semantic Families (`SemanticFamily`)

Aligned with WAI-ARIA 1.2/1.3 and WHATWG HTML semantics, every `SemanticRole` belongs to one of 8 standard families (`#[serde(rename_all = "snake_case")]`):

| # | `SemanticFamily` | Representative `SemanticRole`s | Purpose |
| --- | --- | --- | --- |
| 1 | `document_and_landmarks` | `Document`, `Region`, `Section`, `Header`, `Footer`, `Nav`, `Main`, `Aside`, `Heading`, `Paragraph`, `Article`, `Figure`, `Figcaption`, `Separator` | Document structure and landmark regions (auto-expanded in summary views) |
| 2 | `text_and_inline` | `Text`, `Link`, `Code`, `Pre`, `Quote`, `Emphasis`, `Strong`, `Time`, `Badge` | Readable text and inline semantic elements |
| 3 | `structured_data` | `List`, `ListItem`, `DescriptionList`, `Table`, `Row`, `Cell`, `ColumnHeader`, `RowHeader`, `Tree`, `TreeItem`, `Grid` | Collections and tabular/tree datasets (collapsed and paginated in summaries) |
| 4 | `forms_and_controls` | `Form`, `Button`, `TextInput`, `TextArea`, `Checkbox`, `Radio`, `Switch`, `Select`, `Combobox`, `Option`, `Slider`, `SpinButton`, `DateTime`, `Color`, `FilePicker`, `Progress`, `Meter` | Interactive controls and form inputs |
| 5 | `overlay_and_live_regions` | `Dialog`, `AlertDialog`, `Popover`, `Tooltip`, `Menu`, `MenuItem`, `TabList`, `Tab`, `TabPanel`, `Disclosure`, `Status`, `Alert` | Overlays, menus, tabs, and live announcements (`Off`/`Polite`/`Assertive`) |
| 6 | `rich_media` | `Image`, `Audio`, `Video`, `MediaTrack` | Media nodes and timestamped tracks (captions, chapters, descriptions) readable headlessly |
| 7 | `graphics` | `VectorGraphic`, `Canvas` | Structured vector primitives and canvas nodes |
| 8 | `host_and_custom` | `NativeIsland`, `Custom` | Platform `Native View Island` hosts and JSON Schema-validated custom nodes |

## 2. `SemanticKey` & Deterministic Addressing

- **`SemanticKey`**: Declarative, stable semantic path assigned to every `Semantic Tree` node (e.g. `todo/list`, `todo/item:42`).
- Strictly separate from transient runtime `NodeId` / `WidgetId`: AI Agents, headless CLIs, subtree queries, and custom view overrides address nodes by `SemanticKey`.

## 3. `KernelApp` & Core Governance Primitives

- **`KernelApp`**: UI-free semantic-first application trait encapsulating state, JSON Schema Draft 2020-12 typed `Action` handlers, and `Semantic Tree` projection.
- **`Actor`**: Caller identity (`Human`, `Agent`, `System`, `Plugin`) used for attribution, authorization, concurrency, and auditing.
- **`Action`**: Typed semantic state-mutation primitive carrying `input_schema`, optional `output_schema`, `ActionRisk` (`Read`/`Write`/`Destructive`/`External`), and `Actor` attribution.
- **`Revision`**: Monotonically increasing state version incremented on every committed `Action`, powering optimistic concurrency (`expected_revision`), RFC 6902 incremental patches (`RevisionPatch` / `CatchUpResponse`), and read-only time-travel replay.
- **`EditLease`**: Soft editing lease declared by an attached surface while a human actively edits a node, preventing silent concurrent overwrites by AI Agents.
- **`Capability`**: Default-Deny authorization unit shared by `Agent Kernel` and `Plugin`s to scope observable semantics and executable `Action`s.
- **`Approval`**: Pending approval state machine (`ApprovalRecord`) created when a high-risk `Action` is intercepted by `Capability` policy; all commits and decisions are recorded sequentially in the deterministic `Action Log`.
