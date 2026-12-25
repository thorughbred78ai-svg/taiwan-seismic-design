import os
import unittest
from unittest.mock import patch

os.environ["TELEGRAM_ALLOWED_CHAT_IDS"] = "123"
import bot


class BotTest(unittest.TestCase):
    def test_whitelist_and_id(self):
        state = {"subscriptions": {}}
        self.assertIn("未授權", bot.handle_text(999, "/status", state))
        self.assertIn("999", bot.handle_text(999, "/id", state))

    def test_format_value(self):
        text = bot.format_value({"total": 2, "rows": [{"name": "甲", "v": 1.5}]}, "測試")
        self.assertIn("total: 2", text)
        self.assertIn("name=甲", text)

    def test_push_only_on_change(self):
        state = {"subscriptions": {"123": {"keyword": "", "seen_ids": ["old"]}}}
        with patch.object(bot, "snapshot", return_value=("new", "新狀態")), \
             patch.object(bot, "save_state"):
            messages = bot.new_push_messages(state)
        self.assertEqual(len(messages), 1)
        self.assertIn("新狀態", messages[0][1])
        self.assertEqual(state["subscriptions"]["123"]["seen_ids"], ["new"])
        # Same snapshot again: de-duplicated, no second push.
        with patch.object(bot, "snapshot", return_value=("new", "新狀態")), \
             patch.object(bot, "save_state"):
            self.assertEqual(bot.new_push_messages(state), [])

    def test_push_service_down_once(self):
        state = {"subscriptions": {"123": {"keyword": "", "seen_ids": ["ok"]}}}
        with patch.object(bot, "snapshot", side_effect=OSError("down")), \
             patch.object(bot, "save_state"):
            messages = bot.new_push_messages(state)
            again = bot.new_push_messages(state)
        self.assertEqual(len(messages), 1)
        self.assertIn("無法連線", messages[0][1])
        self.assertEqual(again, [])


if __name__ == "__main__":
    unittest.main()
