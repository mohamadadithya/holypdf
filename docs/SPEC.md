# HolyPDF Specification

HolyPDF is an offline Android app for viewing and processing PDF files. Every operation runs on the device, and no file leaves it.

## Principles

- **Offline only.** The app does not request the `INTERNET` permission.
- **No storage permission.** Files are opened and saved through the Storage Access Framework (SAF).
- **Never overwrite silently.** Every tool writes a new file. The user picks where it goes.
- **Cancellable work.** Every long operation shows progress and can be cancelled.

## Features

| Feature | Phase | Description |
|---|---|---|
| Viewer | 2 | Open, scroll, zoom, jump to a page, search text, open password-protected PDFs |
| Recent files | 2 | List of recently opened files on the home screen |
| Compress | 3 | Three levels (low, medium, high), with the size before and after |
| Merge | 4 | Combine several PDFs in an order the user picks |
| Split | 4 | Extract page ranges, such as `1-3, 5, 8-10`, into new files |
| Page editor | 4 | Rotate, delete, and reorder pages from a thumbnail grid |
| Images to PDF | 4 | One page per image, in an order the user picks |
| PDF to images | 4 | Export pages as JPEG or PNG |
| Protect | 4 | Add a password |
| Unlock | 4 | Remove a password, which requires knowing it |

## Screen Flow

```mermaid
flowchart LR
    Home -->|open file or recent file| Viewer
    Home -->|pick a tool| Pick[Pick input files]
    Pick --> Options[Tool options]
    Options --> Run[Progress]
    Run -->|cancel| Options
    Run --> Result
    Result -->|open| Viewer
    Result -->|share| Share[Android share sheet]
    Result -->|done| Home
```

Every tool follows the same four steps: pick input, set options, run, result. In step 4, the user picks the output location with the SAF "save as" dialog.

## Wireframes

### Home

```
+--------------------------------+
| HolyPDF                    [⋮] |
+--------------------------------+
| [ Open PDF ]                   |
|                                |
| Tools                          |
| +--------+--------+--------+   |
| |Compress| Merge  | Split  |   |
| +--------+--------+--------+   |
| | Pages  |Img>PDF |PDF>Img |   |
| +--------+--------+--------+   |
| |Protect | Unlock |        |   |
| +--------+--------+--------+   |
|                                |
| Recent                         |
| report.pdf         2 hours ago |
| invoice-march.pdf    yesterday |
+--------------------------------+
```

### Viewer

```
+--------------------------------+
| [<] report.pdf        [🔍] [⋮] |
+--------------------------------+
|                                |
|   +------------------------+   |
|   |                        |   |
|   |        page 3          |   |
|   |                        |   |
|   +------------------------+   |
|                                |
|              3 / 24            |
+--------------------------------+
```

The menu (⋮) offers "Go to page" and "Open with tool", which sends the current file to any tool.

### Tool (Compress as the example)

```
+--------------------------------+
| [<] Compress                   |
+--------------------------------+
| report.pdf            12.4 MB  |
|                                |
| Level                          |
| ( ) Low     best quality       |
| (•) Medium  balanced           |
| ( ) High    smallest file      |
|                                |
| [        Compress        ]     |
+--------------------------------+

+--------------------------------+
| Compressing...   page 8 of 24  |
| [=========-----------]         |
| [         Cancel         ]     |
+--------------------------------+

+--------------------------------+
| Done                           |
| 12.4 MB  ->  3.1 MB            |
| [ Save as... ] [ Share ] [Open]|
+--------------------------------+
```

## Out of Scope

These are not planned in the roadmap: text and annotation editing, OCR, form filling, digital signatures, cloud storage integration, and converting Office documents.
