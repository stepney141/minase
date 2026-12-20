import unittest

from phase1 import (
    Branch, Sweep, aggregate, collect_queries, collect_sweep, graph_measurement,
    query_measurement, summarize,
)

MOVE = "13,14,255,0"


def graph(result="unresolved", visits=2, reason="visit_limit"):
    return graph_measurement({
        "result": result, "reason": reason, "visits": {"total": visits},
        "generation_seconds": 0.25, "verification_seconds": 0.5,
        "resources": {"vm_hwm_kib": 64},
    })


def query_row(outcome="unknown", visits=2, plies=None, reason="node_budget", **fields):
    return {
        "outcome": outcome, "mate_plies": plies, "reason": reason,
        "visits": visits, "seconds": 0.5, "max_rss_kib": 128, **fields,
    }


def query(outcome="unknown", visits=2, plies=None, reason="node_budget"):
    return query_measurement(query_row(outcome, visits, plies, reason))


def far(ply, **results):
    return Branch(ply, MOVE, 20, "visit_limit", {
        "A": graph(), "B": graph(), "B2": graph(),
        "C": query(), "D": query(), "C18": query(), **results,
    })


def near(ply, **results):
    return Branch(ply, MOVE, 12, "visit_limit", {
        "A": graph(), "C": query(), "D": query(), **results,
    })


def departure(ply):
    return {"ply": ply, "move": MOVE}


class Phase1Test(unittest.TestCase):
    def test_branch_report_keeps_solved_departures_and_uses_the_final_sweep_reason(self):
        def row(pass_num, ply, result, reason):
            return {
                "pass": pass_num, "ply": ply, "move": MOVE, "deadline_ply": 15,
                "result": result, "reason": reason, "visit_limit": 10,
            }

        a = {
            **row(3, 5, "unresolved", "attacker_wins_in_bounded_graph"),
            "trial": "graph", "trial_visit_limit": 10, "visits": {"total": 6},
            "generation_seconds": 0.125, "verification_seconds": 0.0,
            "resources": {"vm_hwm_kib": 128},
        }
        sweep = collect_sweep([
            row(1, 1, "verified", "closed"),
            row(1, 3, "unresolved", "visit_limit"),
            row(1, 5, "unresolved", "visit_limit"),
            row(2, 3, "verified", "finite"),
            row(2, 5, "unresolved", "missing_reply"),
            a,
        ], [{**departure(ply), "deadline_ply": 15} for ply in (1, 3, 5)])
        self.assertEqual((len(sweep.branches), sweep.first_verified, sweep.retry_verified), (3, 1, 1))
        self.assertTrue(sweep.test_run)
        self.assertEqual([
            (branch.ply, branch.remaining, branch.reason, list(branch.results))
            for branch in sweep.branches
        ], [(1, 14, "closed", []), (3, 12, "finite", []), (5, 10, "missing_reply", ["A"])])

    def test_missing_first_pass_or_mismatched_departure_list_is_rejected(self):
        with self.assertRaisesRegex(ValueError, "no first-pass"):
            collect_sweep([], [])
        listed = [{**departure(1), "deadline_ply": 11}, {**departure(3), "deadline_ply": 11}]
        solved = {**listed[0], "pass": 1, "result": "verified", "reason": "closed",
                  "visit_limit": 2_000_000}
        for other in (listed, [{**listed[0], "move": "14,13,255,0"}]):
            with self.subTest(other=other), self.assertRaisesRegex(ValueError, "departure list"):
                collect_sweep([solved], other)

    def test_nonproduction_graph_trial_is_not_mistaken_for_production(self):
        listed = {**departure(1), "deadline_ply": 11}
        first = {**listed, "pass": 1, "result": "unresolved", "visit_limit": 2_000_000}
        retry = {**first, "pass": 2, "reason": "visit_limit", "visit_limit": 20_000_000}
        a = {
            **retry, "pass": 3, "trial": "graph", "trial_visit_limit": 20_000_000,
            "visits": {"total": 20_000_000},
            "generation_seconds": 1, "verification_seconds": 0,
            "resources": {"vm_hwm_kib": 128},
        }
        self.assertFalse(collect_sweep([first, retry, a], [listed]).test_run)
        scaled_a = {**a, "trial_visit_limit": 200_000}
        self.assertTrue(collect_sweep([first, retry, scaled_a], [listed]).test_run)

    def test_graph_wins_only_leave_the_branch_unresolved(self):
        for reason in ["attacker_wins_in_graph", "attacker_wins_in_bounded_graph"]:
            with self.subTest(reason=reason):
                result = graph(reason=reason)
                self.assertEqual(result.conclusion, "未解決")
                self.assertEqual(result.text(), f"未解決 ({reason})")

    def test_query_conclusions_distinguish_departure_and_exhaustion(self):
        for outcome, plies, expected in [
            ("no_mate", None, "不詰"),
            ("ends_without_attacker_win", None, "不詰"),
            ("mate", 5, "詰み (5手)"),
            ("attacker_wins_by_departure", None, "詰み (0手)"),
            ("unknown", None, "未解決 (node_budget)"),
            ("excluded_exhaustion_grace", None, "対象外"),
        ]:
            with self.subTest(outcome=outcome):
                self.assertEqual(query(outcome, plies=plies).text(), expected)

    def test_adoption_considers_only_branches_not_resolved_by_a(self):
        branches = [
            far(1, A=graph(reason="attacker_wins_in_graph"), B=graph("verified"),
                C=query("ends_without_attacker_win")),
            near(3, C=query("mate", plies=3), D=query("mate", plies=5)),
            far(5, A=graph("verified"), B=graph("verified"), C=query("no_mate")),
        ]
        result = summarize(8, 3, 2, branches)
        self.assertEqual(result["branches"], 8)
        self.assertEqual(result["pass1_verified"], 3)
        self.assertEqual(result["pass2_verified"], 2)
        self.assertEqual(result["unresolved"], [departure(1), departure(3), departure(5)])
        self.assertEqual(result["unresolved_after_a"], [departure(1), departure(3)])
        self.assertEqual(result["finite_graph"], {
            "decision": "採用", "eligible": 1, "count": 1, "branches": [departure(1)],
        })
        self.assertEqual(result["fresh_dfpn"], {
            "decision": "不採用", "eligible": 2, "count": 0, "branches": [],
        })
        self.assertEqual(result["confirmed_early_mates"], {
            "decision": "採用", "eligible": 2, "count": 1,
            "branches": [{**departure(3), "C_plies": 3, "D_plies": 5}],
        })

    def test_decisions_distinguish_no_eligible_branch_from_no_success(self):
        result = summarize(1, 0, 0, [near(1, C=query("excluded_exhaustion_grace"))])
        for name in ["finite_graph", "fresh_dfpn", "confirmed_early_mates"]:
            with self.subTest(name=name):
                self.assertEqual(result[name], {
                    "decision": "見送り", "eligible": 0, "count": 0, "branches": [],
                })
        result = summarize(1, 0, 0, [far(1, B2=graph("verified"), D=query("no_mate"))])
        for name in ["finite_graph", "fresh_dfpn", "confirmed_early_mates"]:
            with self.subTest(name=name):
                self.assertEqual(result[name], {
                    "decision": "不採用", "eligible": 1, "count": 0, "branches": [],
                })

    def test_diagnostics_separate_class_disagreements_and_mate_length(self):
        result = summarize(5, 0, 0, [
            near(1, A=graph("verified"), D=query("no_mate")),
            near(3, C=query("mate", plies=3), D=query("mate", plies=1)),
            near(5, C=query("no_mate"), D=query("ends_without_attacker_win")),
            near(7, C=query("excluded_exhaustion_grace"), D=query("no_mate")),
            near(9, C=query("mate", plies=1), D=query("attacker_wins_by_departure")),
        ])
        self.assertEqual(result["conclusion_disagreements"], {
            "count": 2, "branches": [
                {**departure(1), "C": "未解決", "D": "不詰"},
                {**departure(7), "C": "対象外", "D": "不詰"},
            ],
        })
        self.assertEqual(result["mate_length_disagreements"], {
            "count": 2, "branches": [
                {**departure(3), "C_plies": 3, "D_plies": 1},
                {**departure(9), "C_plies": 1, "D_plies": 0},
            ],
        })
        self.assertEqual(result["history_only_no_mate"], [departure(1), departure(7)])

    def test_departure_wins_are_reported_but_do_not_establish_an_early_mate_by_query(self):
        result = summarize(2, 0, 0, [
            near(1, C=query("attacker_wins_by_departure"), D=query("attacker_wins_by_departure")),
            near(3, C=query("mate", plies=3), D=query("attacker_wins_by_departure")),
        ])
        self.assertEqual(result["confirmed_early_mates"], {
            "decision": "不採用", "eligible": 2, "count": 0, "branches": [],
        })
        self.assertEqual(result["departure_mates"], {
            "count": 2, "branches": [
                {**departure(1), "C_outcome": "attacker_wins_by_departure",
                 "D_outcome": "attacker_wins_by_departure", "C_plies": 0, "D_plies": 0},
                {**departure(3), "C_outcome": "mate", "D_outcome": "attacker_wins_by_departure",
                 "C_plies": 3, "D_plies": 0},
            ],
        })

    def test_contradiction_and_monotonicity_violation_suspend_all_decisions(self):
        branches = [
            far(1, B=graph("verified"), C=query("no_mate"), D=query("mate", plies=3)),
            far(3, C18=query(reason="contradiction"), C=query("no_mate")),
            near(5, C=query("mate", plies=1), D=query("no_mate")),
        ]
        result = summarize(3, 0, 0, branches)
        self.assertEqual(result["anomalies"], [
            {**departure(1), "issues": [{"reason": "fresh_no_mate_history_mate"}]},
            {**departure(3), "issues": [{"reason": "contradiction", "candidate": "C18"}]},
        ])
        self.assertIn({**departure(5), "C": "詰み", "D": "不詰"},
                      result["conclusion_disagreements"]["branches"])
        for field in ("finite_graph", "fresh_dfpn", "confirmed_early_mates"):
            self.assertEqual(result[field]["decision"], "異常あり（判定保留）")
        self.assertEqual(result["order_comparison"]["selected"], "異常あり（判定保留）")

    def test_order_requires_history_to_confirm_both_fresh_mate_budgets(self):
        for history in ("no_mate", "unknown"):
            with self.subTest(history=history):
                branch = far(1, B2=graph("verified", 7), C=query("mate", 4, 1),
                             C18=query("mate", 3, 1), D=query(history, 80))
                result = summarize(1, 0, 0, [branch])
                self.assertEqual(result["anomalies"], [])
                self.assertEqual(result["order_comparison"]["orders"], {
                    "C": {"resolved": 0, "visits": 0},
                    "B2+C18": {"resolved": 1, "visits": 7},
                    "C18+B2": {"resolved": 1, "visits": 10},
                })

    def test_order_comparison_charges_only_steps_before_a_conclusion(self):
        branches = [
            far(1, B=graph("verified"), C=query("no_mate", 12), C18=query("no_mate", 6)),
            far(3, B2=graph("verified"), C=query("mate", 15, 3), D=query("mate", 50, 5),
                C18=query(visits=8)),
            far(5, A=graph("verified"), C=query("no_mate", 20), C18=query("no_mate", 18)),
            far(7, B2=graph("verified", 4), C=query("excluded_exhaustion_grace"),
                C18=query("excluded_exhaustion_grace", 9)),
            near(9, C=query("no_mate", 1)),
            far(11, B2=graph("verified", 3), C=query("no_mate", 4), C18=query("no_mate", 2)),
        ]
        result = summarize(6, 0, 0, branches)["order_comparison"]
        self.assertEqual(result["eligible"], 4)
        self.assertEqual(result["orders"], {
            "C": {"resolved": 3, "visits": 31},
            "B2+C18": {"resolved": 4, "visits": 17},
            "C18+B2": {"resolved": 4, "visits": 22},
        })
        self.assertEqual(result["preferred"], "B2+C18")
        self.assertEqual(result["selected"], "B2+C18")

    def test_order_maximizes_conclusions_before_minimizing_visits(self):
        branches = [
            far(1, C=query("no_mate", 3), C18=query("no_mate", 5)),
            far(3, B2=graph("verified", 8), C18=query(visits=6)),
        ]
        result = summarize(2, 0, 0, branches)["order_comparison"]
        self.assertEqual(result["preferred"], "B2+C18")
        self.assertEqual(result["selected"], "見送り")

    def test_order_keeps_the_default_if_best_counts_and_visits_tie(self):
        branch = far(1, B=graph("verified"), B2=graph("verified", 5),
                     C=query("no_mate", 5), C18=query("no_mate", 5))
        result = summarize(1, 0, 0, [branch])["order_comparison"]
        self.assertEqual(result["preferred"], "既定の順序")
        self.assertEqual(result["selected"], "既定の順序")

    def test_nonproduction_query_settings_are_reported_without_adoption(self):
        for field, value in (("mode", "history"), ("visit_limit", 19), ("hash_mib", 512)):
            with self.subTest(field=field):
                branch = near(1, C=query("no_mate"))
                sweep = Sweep(0, 0, [branch], False)
                c = query_row("no_mate", candidate="C", ply=1, move=MOVE, remaining=12,
                              mode="fresh", visit_limit=20_000_000, hash_mib=1024)
                d = query_row(candidate="D", ply=1, move=MOVE, remaining=12,
                              mode="history", visit_limit=20_000_000, hash_mib=1024)
                collect_queries(sweep, [{**c, field: value}, d])
                result = summarize(1, 0, 0, sweep.branches, test_run=sweep.test_run)
                self.assertTrue(result["test_run"])
                self.assertEqual(result["fresh_dfpn"]["count"], 1)
                for name in ("finite_graph", "fresh_dfpn", "confirmed_early_mates"):
                    self.assertEqual(result[name]["decision"], "試験用の設定（判定なし）")
                self.assertEqual(result["order_comparison"]["selected"], "試験用の設定（判定なし）")

    def test_aggregate_can_adopt_both_methods_when_separate_runs_cannot(self):
        graph_run = Sweep(0, 0, [far(1, B=graph("verified"), B2=graph("verified", 4))], False)
        fresh_run = Sweep(0, 0, [far(1, C=query("no_mate", 12), C18=query("no_mate", 6))], False)
        result = aggregate({"graph-run": graph_run, "fresh-run": fresh_run})
        self.assertEqual(result["finite_graph"], {
            "decision": "採用", "eligible": 2, "count": 1,
            "branches": [{**departure(1), "directory": "graph-run"}],
        })
        self.assertEqual(result["fresh_dfpn"], {
            "decision": "採用", "eligible": 2, "count": 1,
            "branches": [{**departure(1), "directory": "fresh-run"}],
        })
        self.assertEqual(result["confirmed_early_mates"], {
            "decision": "不採用", "eligible": 2, "count": 0, "branches": [],
        })
        self.assertEqual(result["order_comparison"]["orders"], {
            "C": {"resolved": 1, "visits": 12},
            "B2+C18": {"resolved": 2, "visits": 12},
            "C18+B2": {"resolved": 2, "visits": 12},
        })
        self.assertEqual(result["order_comparison"]["selected"], "既定の順序")

    def test_aggregate_preserves_anomaly_and_test_run_holds(self):
        good = Sweep(0, 0, [far(1, B=graph("verified"), C=query("no_mate"))], False)
        for bad, decision in [
            (Sweep(0, 0, [near(3)], True), "試験用の設定（判定なし）"),
            (Sweep(0, 0, [near(3, D=query(reason="contradiction"))], False), "異常あり（判定保留）"),
        ]:
            with self.subTest(decision=decision):
                result = aggregate({"good": good, "bad": bad})
                self.assertEqual(result["finite_graph"]["decision"], decision)
                self.assertEqual(result["fresh_dfpn"]["decision"], decision)
                self.assertEqual(result["order_comparison"]["selected"], decision)
