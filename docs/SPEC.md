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
| Viewer | 2 | Open, scroll, zoom, jump to a page, search text, select and copy text, open password-protected PDFs, open PDFs from other apps ("Open with") |
| Recent files | 2 | List of recently opened files on the home screen |
| Compress | 3 | Three levels (low, medium, high), with the size before and after |
| Merge | 4 | Combine several PDFs in an order the user picks |
| Split | 4 | Extract page ranges, such as `1-3, 5, 8-10`, into new files |
| Page editor | 4 | Rotate, delete, and reorder pages from a thumbnail grid |
| Images to PDF | 4 | One page per image, in an order the user picks |
| PDF to images | 4 | Export pages as JPEG or PNG |
| Scan | 4 | Turn photos of paper into a PDF: find the page, straighten it, clean it up in color, gray, or black and white, and paint over fingers |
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
| |  Scan  |Compress| Merge  |   |
| +--------+--------+--------+   |
| | Split  | Pages  |Img>PDF |   |
| +--------+--------+--------+   |
| |PDF>Img |Protect | Unlock |   |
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

### Scan

```
+--------------------------------+
| [<] Scan                       |
+--------------------------------+
| +----+  Page 1                 |
| |    |  [ Adjust corners ]     |
| +----+  [turn][^][v][x]        |
| [     Take next photo     ]    |
| [       Add photos        ]    |
|                                |
| Look                           |
| (•) Color                      |
| ( ) Gray                       |
| ( ) Black and white            |
| ( ) Original                   |
|                                |
| Clean up                       |
| Remove fingers            ( o) |
|                                |
| [        Make PDF         ]    |
+--------------------------------+

+--------------------------------+
| [<] Adjust corners             |
+--------------------------------+
|     o------------------o       |
|     |                  |       |
|     |  photo, with the |       |
|    |   page outlined   |       |
|    o--------------------o      |
|                                |
| [ Whole photo ]   [  Done  ]   |
+--------------------------------+
```

Each photo joins the list with its page already cut out. When no page stands out, the list says so and the whole photo is used until the user sets the corners. Sides of bent paper are followed and come out straight; the user only sets the corners. "Remove fingers" is off at first: it paints paper over fingers that reach in from the edge, and the pages in the list show the result. Text under a finger is lost, and skin-colored print at the edge can go too. Leaving with pages that are not in a saved PDF asks first.

## Out of Scope

These are not planned in the roadmap: text and annotation editing, OCR, form filling, digital signatures, cloud storage integration, and converting Office documents.
