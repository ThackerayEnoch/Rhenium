import unittest

import convert_problem_html_to_md as conv


class ConvertProblemHtmlToMdTests(unittest.TestCase):
    def test_p2582_katex_and_entities_convert_cleanly_in_markdown_safe_mode(self) -> None:
        desc = (
            '<span style="color:#404040;font-size:16px;">给出 </span>'
            '<span class="katex"><span class="katex-html"><span class="strut"></span>'
            '<span class="mord mathnormal">N</span></span></span>'
            '<span style="color:#404040;"> 个顶点、</span>'
            '<span class="katex"><span class="katex-html"><span class="mord mathnormal">M</span></span></span>'
            '<span> 条边。</span>'
        )
        out, changed = conv.html_to_markdown(desc, preserve_markdown=True)
        self.assertTrue(changed)
        self.assertEqual(out, "给出 N 个顶点、M 条边。")
        # Idempotent on second run
        out2, changed2 = conv.html_to_markdown(out, preserve_markdown=True)
        self.assertFalse(changed2)
        self.assertEqual(out2, out)

        inp = (
            '<p style="color:#404040;">第 1 行 2 个整数 N,M（'
            '<span class="mord">1</span><span class="mrel">≤</span>'
            '<span class="mord mathnormal">N</span><span class="mpunct">,</span>'
            '<span class="mord mathnormal">M</span><span class="mrel">≤</span>'
            '<span class="mord">1</span><span class="mord"><span class="mord">0</span>'
            '<span class="msupsub"><span class="mord mtight"><sup>5</sup></span></span></span>'
            '）。<br /> 接下来 M 行。</p>'
        )
        inp_out, inp_changed = conv.html_to_markdown(inp, preserve_markdown=True)
        self.assertTrue(inp_changed)
        self.assertEqual(inp_out, "第 1 行 2 个整数 N,M（1≤N,M≤10$^{5}$）。  \n接下来 M 行。")

        out_desc = "包含 N 个整数 A(1)&#44; A(2)&#44; …&#44; A(N)。\n<br /> <br />"
        out_res, out_changed = conv.html_to_markdown(out_desc, preserve_markdown=True)
        self.assertTrue(out_changed)
        self.assertEqual(out_res, "包含 N 个整数 A(1), A(2), …, A(N)。")

        hint_res, hint_changed = conv.html_to_markdown("<br />", preserve_markdown=True)
        self.assertTrue(hint_changed)
        self.assertEqual(hint_res, "")

    def test_katex_mathml_is_skipped_without_duplicating_text(self) -> None:
        raw = (
            '<span class="katex">'
            '<span class="katex-mathml"><math><semantics><mi>N</mi><annotation>N</annotation></semantics></math></span>'
            '<span class="katex-html"><span class="mord mathnormal">N</span></span>'
            "</span> 个点"
        )
        out, changed = conv.html_to_markdown(raw, preserve_markdown=True)
        self.assertTrue(changed)
        self.assertEqual(out, "N 个点")

    def test_markdown_safe_preserves_code_blocks_inline_code_and_lists(self) -> None:
        raw = (
            "## 说明\n\n"
            "第一行输入 $N, M$（$1 \\le N, M \\le 10^5$）。<br />\n"
            "- 点 $1$ 到 $N$\n"
            "- 保留 `<span>` 与 `<br />` 字面量\n\n"
            "```cpp\n"
            "#include <iostream>\n"
            "int main() { return 0; }\n"
            "```\n\n"
            "计算 $A &amp; B$ 的值。\n"
        )
        out, changed = conv.html_to_markdown(raw, preserve_markdown=True)
        self.assertTrue(changed)
        self.assertIn("## 说明", out)
        self.assertIn("- 点 $1$ 到 $N$\n- 保留 `<span>` 与 `<br />` 字面量", out)
        self.assertIn("```cpp\n#include <iostream>\nint main() { return 0; }\n```", out)
        self.assertIn("计算 $A & B$ 的值。", out)

        out2, changed2 = conv.html_to_markdown(out, preserve_markdown=True)
        self.assertFalse(changed2)
        self.assertEqual(out2, out)

    def test_pure_markdown_with_cpp_angle_brackets_is_untouched(self) -> None:
        raw = "求 $a+b$。\n```cpp\n#include <iostream>\nint main() { return 0; }\n```"
        out, changed = conv.html_to_markdown(raw, preserve_markdown=True)
        self.assertFalse(changed)
        self.assertEqual(out, raw)


if __name__ == "__main__":
    unittest.main()
