# IDA fragility

`POST /api/fragility/ida` fits a lognormal fragility curve to caller-supplied IDA collapse intensities (concept after international MIT OpenSeesPy IDA examples; no code copied). Existing modal/SDOF/pushover remain. It does not simulate structures or judge compliance; insufficient data returns `cannot_judge`.
