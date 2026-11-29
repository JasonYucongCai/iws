# AI Adjustment Writer

`iws_si_ai_adjustment_write.exe` writes only to the explicitly supplied corpus database and SI entry. It does not call an AI service.

```powershell
& .\iws_si_ai_adjustment_write.exe set --id '<SI_ID>' --section SI_Section_1_3 --from .\abstract.md --database 'D:\SI\Books\CFA_L1_V1\corpus.sqlite'
& .\iws_si_ai_adjustment_write.exe append-run --id '<SI_ID>' --run-id review-2026-10-29 --from .\summary.md --database 'D:\SI\Books\CFA_L1_V1\corpus.sqlite'
```

`set` is allowlisted, transactional, and records the old value. Section 4 cannot be replaced: `append-run` appends a unique run ID and summary while retaining previous runs. The version fields, SI_ID, and BLOB cannot be edited by this tool. See [the writing methodology](../ai_adjustment_write_methodologies/writing.md).