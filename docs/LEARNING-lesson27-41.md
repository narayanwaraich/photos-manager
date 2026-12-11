# Lesson 27: what a photo knows about itself, why "10:15" is not a moment in time, and why search needs an index

**Read while the agent works on TASK-3A (about 10 minutes; one optional one-minute experiment at the end, nothing that touches your photos).** Every part comes from a decision in the task.

## 1. A photo carries a label on its back (EXIF, IPTC, XMP, ExifTool)

A JPEG or HEIC file is not only pixels. Inside the same file there are small blocks of text and numbers: the camera maker and model, the lens, ISO, the time the shutter fired, sometimes the GPS position, sometimes a caption someone typed. Three standards store them, and you will see their names in the task:

- **EXIF**: written by the camera (time, camera, exposure, GPS).
- **IPTC**: written by photo software and agencies (captions, keywords).
- **XMP**: a more flexible text format (Adobe and others).

**ExifTool** is a Perl program that reads all three for hundreds of file types. The app does not read these blocks itself; it starts ExifTool as a **child process** (like running `node script.js` from your own code) and reads its JSON answer. Starting that process is slow compared to reading one photo (it loads Perl first), so the task sends **50 files at a time** instead of starting it 50 times. React analogy: one `fetch` for 50 ids instead of 50 `fetch` calls.

**What if one file out of 50 is damaged and ExifTool hangs?** The task does what `git bisect` does: split the batch into halves, retry each half, and keep splitting until the one bad file is alone. The other 49 get their details; the bad one is marked `failed` with a fixed code. That is the phase gate "malformed metadata never crashes a scan".

## 2. "2024:03:14 10:15:30" is not a moment in time

A photo's time in EXIF is a **clock reading with no time zone**: it says "10:15 on the wall", not "10:15 in Delhi". A true moment (a UTC instant) needs the zone too, and many cameras do not record it.

You know this from JavaScript. Run the experiment at the end: `new Date("2024-03-14T10:15:30")` (no `Z`) means 10:15 **in the computer's zone**, while `new Date("2024-03-14T10:15:30Z")` means 10:15 **UTC**. They are different numbers.

The task (D58) stores the clock reading **as if it were UTC**. A photo taken at 23:50 in Vancouver then stays on its own calendar day when you filter "March 14", wherever you open the app. If the file also says its UTC offset, that goes in a second column (`tz_offset_min`) for later. The price: when a photo has no EXIF time and the app falls back to the **file's modified time**, that one *is* a real instant, so a day filter can be off by the zone difference for those photos. The column `date_taken_source` says which kind each photo has (risk 113).

Two more date traps the task handles: cameras that write `0000:00:00 00:00:00` when their clock was never set, and impossible dates such as month 13. They are skipped and the next source is tried: `DateTimeOriginal`, then `CreateDate`, then `ModifyDate`, then a date in the **file name** (`IMG_20240314_101530.jpg`), then the file time.

## 3. Coordinates have signs, and (0, 0) is a lie

GPS in EXIF is stored as a positive number plus a letter: `28.6139` and `N`. For the southern or western hemisphere the letter is `S` or `W` and the app must turn that into a **negative** number (Vancouver's longitude is negative). If the code takes the number and forgets the letter, a photo from Vancouver lands in Asia. That is why the task has a test called `gps_south_and_west_are_negative` and a mutation that removes the sign on purpose to see the test fail. Some cameras write latitude 0, longitude 0 when they have no fix; "null island" in the Atlantic is not a real photo location, so the task treats exactly (0, 0) as "no location".

GPS is the most sensitive thing in a photo. The task keeps it out of lists, logs and error messages, and shows it only in the detail views as plain numbers.

## 4. Why search uses an index, not `LIKE`

`WHERE filename LIKE '%img%'` makes SQLite read **every row** and look inside every name: at 100,000 photos that is 100,000 string searches per keystroke. A **full-text index** (SQLite's FTS5) works like the index at the back of a book: for each word, a list of the rows that contain it. Looking up "img" or "delhi" touches only those rows. Typing `cafe` can also find `Café` because the index removes accents.

The catch: the string you give an FTS index is itself a small **query language** (it knows `AND`, `OR`, quotes, `*`). If you pass the user's raw text, someone searching for `"` gets an error and someone searching `a OR b` gets surprising results. It is the same idea as SQL injection, one level up. So the task turns the typed words into quoted prefix terms and sends them as **one bound value**; a test (`search_text_with_fts_operators_is_literal`) types operator characters on purpose. For the filters (date, camera, size...) the rule is stricter: the SQL text is built from fixed pieces, and a test proves that hostile strings do not change the SQL text at all (`sql_text_depends_only_on_the_filter_shape`).

## 5. Two design habits you will see in the task

**The to-do list is computed from the data, not saved.** The metadata job does not keep a saved list of "photos still to do". Each run asks the catalogue: which photos have no details yet, or whose file changed (size, modified time, name) since I read it? Whatever is missing *is* the queue. If the app is killed in the middle, nothing needs repairing: the next start asks the same question and carries on. In React terms: derived state instead of state you must keep in sync.

**A narrow table for the question you ask often, a wide table for the rest.** "Does this photo already have its details?" is asked for every photo at every start. The full JSON dump (up to 256 KB per photo) is stored in a **separate table**, so that question only touches small rows. It is the same reason you would not put a large blob inside the Redux slice that every component reads.

## Try it yourself (optional, 1 minute, Mac Terminal; nothing touches your photos)

```bash
node -e 'console.log(new Date("2024-03-14T10:15:30").getTime(), new Date("2024-03-14T10:15:30Z").getTime(), Date.UTC(2024,2,14,10,15,30))'
node -e 'console.log("Ärger".toLowerCase() === "ärger", "STRASSE".toLowerCase(), [..."1️⃣"].length, [...new Intl.Segmenter().segment("1️⃣")].length)'
```

Expected: the first line prints three numbers; the first differs from the other two by your time zone's offset (for India: 19,800,000 milliseconds, which is 5 hours 30 minutes), and the second and third are equal. The second line prints `true`, `strasse` and then two numbers: the emoji `1️⃣` is **three code points but one grapheme** (one "character" to a person). That is why the tag-emoji check in the task uses `Intl.Segmenter` and not `.length`. SQLite's built-in case-insensitive compare only handles plain English letters, which is why tag names get a separate normalised key (`name_key`).
