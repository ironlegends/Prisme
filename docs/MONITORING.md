# Monitoring

Open **Monitoring** and choose a numbered page. Each profile has four pages of four cards. The initial layouts show general load, Prisme resource usage, cooling and motherboard readings. A missing reading appears as a dash.

![The Monitoring page: four dials for the processor, the memory, the graphics card and its temperature, the curve of the processor, and the apps that use it the most](images/monitoring.webp)

## Arrange the dashboard

- Select a card, then choose its sensor, chart style, color or width. Drag one card onto another to exchange both cards and their settings. Dropping outside the card row cancels the exchange.
- **Compact** uses shorter cards to give the chart more room. **Default** restores the current page only. Save a profile to keep the page selection and customizations. Earlier profiles open on page 1 with their existing cards.
- **Live** shows up to 90 samples. The other ranges show minute averages for one, six or 24 hours. Gaps stay empty. The summary uses available readings only.

## Check Prisme itself

Page 2 compares **Prisme CPU** and **Prisme RAM** with the whole machine. CPU time includes the current process’s user and kernel time across all threads, divided by elapsed time and the number of active logical processors. Values use tenths of a percent. The first sample establishes a baseline. RAM shows the process working set, rounded up to MiB, including resident shared pages.

The dashboard uses the existing sensor worker at roughly one sample per second. Background monitoring starts only when you explicitly enable it. It ends when disabled or when Prisme exits. Profiles cannot enable it.

## See who is using the PC

Each processor, memory and GPU card names the application that uses the most of it. The list beside the chart ranks the others. Point at the chart to see the three biggest at that second, or click a peak to hold the list there. **Live** returns to the present. **See all** replaces the chart with a table of every application, sorted by any column.

Select an application to see where it comes from: what started it, when, its file, its signature and its account. **Processes** lists its parts, down to one process. Everything is read only: Prisme closes nothing and changes nothing. On an approved phone, tap a measure in **System** for the same list.

![The table of every application, with its processor, memory, graphics, video memory, and reads and writes](images/monitoring-apps.webp)

- **One line per application.** A program answers for what it starts, except when what it starts is an application of its own: a game keeps its line outside its launcher. Services carry their own name instead of `svchost.exe`.
- **Processor** is the share of processor time, like the total on the card, so the lines add up. Task Manager often shows more for the same work, because it also counts the extra speed of turbo.
- **Memory** is the private memory of each application. Shared pages, the kernel and the memory that Windows keeps compressed belong to no line, because Windows does not say whose they are.
- **GPU** is the busiest engine of each application, as Windows counts it. The total comes from NVIDIA, so the two can differ. **Video memory** is approximate, because Windows counts shared images several times.
- **Reads and writes** combines files, devices and part of the network. Windows does not split them, and gives no temperature or power for one application, without administrator rights. Prisme asks for none.
- A value that Windows withholds reads **Not available** or shows a dash.

The names and values of the last 90 samples stay in memory and disappear with the shared history. They never enter the CSV export or a profile. Command lines are never read.

## Set a visual alert

Select a card, enable **Alert** and adjust **Threshold** in the sensor’s own units. Click the number to enter an exact value. A fresh reading at or above the threshold highlights the card and displays **Threshold reached**. A dashed line marks an in-range threshold. Missing or stale readings cannot trigger an alert.

**Test** displays a labeled alert on that card for four seconds. It adds no readings. Alerts stay on the dashboard and trigger no command, popup or notification. A new sensor gets its own threshold setting. The old sensor’s limit never transfers to a different unit.

The optional CSV export retains the existing timestamp and 14 hardware sensor columns. A minute with only process readings leaves a gap. Process readings stay in memory. **Clear** removes the shared history for all pages and keeps earlier CSV files.

## Checks

Synthetic tests cover counter deltas, missing values, profile validation, page switching, drag paths, compact layouts and threshold expiration. The isolated Windows test `python tools/tests/windows/test_monitor07.py PATH_TO_STUDIO_LAB_EXE` exercises both 950 × 696 and 1344 × 836 layouts and reopens a saved profile without enabling background collection.
