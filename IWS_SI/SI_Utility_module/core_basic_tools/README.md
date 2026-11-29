# SI Core Basic Reader

`iws_si_core_basic.exe` reads the supplied SQLite corpus path directly. It has no dependency on `file_map_sql.sqlite`, the old `runtime/corpora` layout, or a remembered database location.

```powershell
& .\iws_si_core_basic.exe get --id 1b47dc34461af00ad5b623793b7b3f3b --database 'D:\SI\Books\CFA_L1_V1\corpus.sqlite'
& .\iws_si_core_basic.exe section --id 1b47dc34461af00ad5b623793b7b3f3b --label SI_Section_3 --database 'D:\SI\Books\CFA_L1_V1\corpus.sqlite'
& .\iws_si_core_basic.exe search '"time value"' --database 'D:\SI\Books\CFA_L1_V1\corpus.sqlite'
& .\iws_si_core_basic.exe extract-facsimiles --id 1b47dc34461af00ad5b623793b7b3f3b --output .\exported-entry --database 'D:\SI\Books\CFA_L1_V1\corpus.sqlite'
```

The output uses the SL v3.0.9 section labels, keeps `SI_Section_1_9_1` and `SI_Section_1_9_2` separate, and reports `SI_Section_5_2` as a ZIP BLOB. Facsimile extraction restores the Markdown and image files together. See [the reading methodology](../core_basic_methodologies/reading.md).