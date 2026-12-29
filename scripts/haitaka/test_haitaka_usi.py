import unittest

from haitaka_usi import AdapterError, Engine


RULES = (
    "lion-counter:unconditional-non-lion+promotion:standard+lance-last-rank-rescue"
    "+repetition:fourfold-draw+exhaustion:none+royal-capture-only"
)


class RuleSetTests(unittest.TestCase):
    def test_article_33_accepts_supported_rules_in_any_order_and_ascii_case(self):
        for value in (RULES, "+".join(reversed(RULES.upper().split("+")))):
            with self.subTest(value=value):
                engine = Engine(None)
                engine.handle(f"setoption name RuleSet value {value}\r\n")
                self.assertTrue(engine.rules_set)

    def test_article_33_rejects_malformed_or_unsupported_rule_sets(self):
        for value in (
            "", "L1,P0,P3,R1,E1,E2", "L1", "JCSA", "lishogi", "hachu", "hachu+" + RULES,
            RULES.replace("+", ","), "+" + RULES, RULES + "+", RULES.replace("+", "++", 1),
            RULES + "+ROYAL-CAPTURE-ONLY", RULES + "+exhaustion:standard",
            RULES + "+unknown", RULES.replace("+promotion:standard", ""),
            RULES.replace("exhaustion:none", "exhaustion:standard"),
            RULES.replace("rank", "ranK"), RULES.replace("+", " +", 1), RULES + " ",
        ):
            with self.subTest(value=value):
                engine = Engine(None)
                with self.assertRaises(AdapterError):
                    engine.handle(f"setoption name RuleSet value {value}\n")
                self.assertFalse(engine.rules_set)

    def test_ruleset_rejects_an_extra_word_before_value(self):
        engine = Engine(None)
        with self.assertRaises(AdapterError):
            engine.handle(f"setoption name RuleSet extra value {RULES}\n")
        self.assertFalse(engine.rules_set)


if __name__ == "__main__":
    unittest.main()
