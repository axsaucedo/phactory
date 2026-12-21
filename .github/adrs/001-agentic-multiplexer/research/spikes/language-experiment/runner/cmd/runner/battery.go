package main

type BatterySummary struct {
	Passed int `json:"passed"`
	Failed int `json:"failed"`
}

func runBattery(cmd, only string, soakSec int, scale float64) BatterySummary { return BatterySummary{} }
