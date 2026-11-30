# Lesson 17 (file locks): "a file in use" is a setting each program chooses

Written 2026-11-30, from your W3 test. Nothing here changes any file.

## What you did

In PowerShell you ran `[System.IO.File]::Open("...a.jpg", "Open", "ReadWrite", "None")`. The last word, `None`, is the **share mode**: "I am opening this file, and I allow nobody else to open it at the same time." While the handle was open, the app scanned, and the result line said `1 changed`.

## The idea

On Windows every program that opens a file says two things: what it wants to do (read, write) and what it allows others to do (the share mode). If a second program asks for something the first one does not allow, the second open **fails**. The failure is a normal answer from the system, not a crash: "not now".

On the Mac this works differently: by default nothing stops a second program from reading a file that another has open. That is why the same test would not teach you anything on the Mac.

React comparison: it is like two components writing to the same piece of state, except the system, not you, decides who may touch it.

## What the app does with it (from the source I read, not run)

For each file the scanner collects: size, modified time, and an **identity** (a number Windows keeps for the file, which survives renames and moves). To read the identity the app has to open the file; if the open fails, it gets "no identity" (`None`). The rule that compares the old and the new record treats "no identity now, but one before" as **different**, so the file is called "changed". That explains your `1 changed`. It does not fully explain `3 unchanged` after you released the lock (by the same logic I expected `1 changed` again), so I do not trust the explanation yet. TASK-2A Part 0 makes the app show exactly what happens, on Windows, before anyone changes the rule.

## The principle to take with you

When a theory explains half of what you saw, it is not the answer; it is a hypothesis. The fix waits for a test that fails for the reason you think. This is the same rule as "show the mutation failing" in every task.

## Try it (laptop, optional, 3 minutes)

In PowerShell:

```powershell
$a = [System.IO.File]::Open("C:\Windows\Temp\lock-test.txt", "OpenOrCreate", "ReadWrite", "None")
Get-Content "C:\Windows\Temp\lock-test.txt"
$a.Close()
Remove-Item "C:\Windows\Temp\lock-test.txt"
```

`Get-Content` fails with an error saying the file is being used by another process (the share mode at work). After `Close()` everything works again. The last line removes the test file.
