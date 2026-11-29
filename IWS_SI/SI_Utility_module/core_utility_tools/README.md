# SI Core Utility

`iws_si_core_utility.exe` provides read-only metadata and integrity checks for one database path.

```powershell
& .\iws_si_core_utility.exe info --database 'D:\SI\Books\CFA_L1_V1\corpus.sqlite'
& .\iws_si_core_utility.exe verify --database 'D:\SI\Books\CFA_L1_V1\corpus.sqlite'
```

The verifier checks SQLite structure, v3.0.9 entry columns, foreign keys, and FTS5 coverage. It does not claim semantic/source verification. See [the database methodology](../core_utility_methodologies/database.md).