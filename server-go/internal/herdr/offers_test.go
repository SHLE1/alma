package herdr

import (
	"slices"
	"testing"
)

func TestReplyOffers(t *testing.T) {
	cases := []struct {
		text string
		want []string
	}{
		{"一点副作用：Mac 上原来只在触控板滚动时才浮出来的滚动条，现在会一直留出 8px 的位置。如果你觉得不齐，我可以把命令框的滚动条单独隐藏，改成右边缘渐隐来提示还有内容。", []string{"把命令框的滚动条单独隐藏，改成右边缘渐隐来提示还有内容"}},
		{"改好了。要不要我顺便把 Android 也改掉？", []string{"把 Android 也改掉"}},
		{"需要我再跑一遍完整的 UI 测试吗？", []string{"跑一遍完整的 UI 测试"}},
		{"我可以提交这个改动，要不要？", []string{"提交这个改动"}},
		{"Fixed the flaky test. Want me to push it? I can also open a pull request if you like.", []string{"Push it", "Open a pull request"}},
		{"Should I bump the version to 0.4.1446 and tag it?", []string{"Bump the version to 0.4.1446 and tag it"}},
		{"我可以确认这个问题已经修好了。", nil},
		{"I can confirm the build passes on mac1.", nil},
		{"I can't reproduce it.", nil},
		{"All done.", nil},
		{"Run it:\n```\nif ok? { I can do it }\n```\nThat's all.", nil},
		{"顺手查到一个小隐患。要不要我顺手把 **TestFlight 的审核备注（补上 DSP 说明）和隐私政策链接**更新进去？这个改动不会重置排队顺序。", []string{"把 TestFlight 的审核备注（补上 DSP 说明）和隐私政策链接更新进去"}},
		{"Want me to update the [README](https://x.dev/r) and *bump* the __version__ to ~~1.0~~ 1.1?", []string{"Update the README and bump the version to 1.0 1.1"}},
		{"I can rename snake_case_name for you.", []string{"Rename snake_case_name"}},
		// What merely holds the words offers nothing.
		{"这一步不需要我们手动处理，重启后会自动生效。", nil},
		{"需要我们自己配置证书。", nil},
		{"要不要改由你决定。", nil},
		{"从日志里我可以看出问题在缓存。", nil},
		{"I could not reproduce it on mac1.", nil},
		{"This means I can drop the old cache.", nil},
		{"I could only find one caller.", nil},
		// A condition before the opener still starts its clause.
		{"你愿意的话我可以把旧接口也删掉。", []string{"把旧接口也删掉"}},
		{"If that looks right, I can merge it.", []string{"Merge it"}},
	}
	for _, c := range cases {
		if got := ReplyOffers(c.text); !reflect.DeepEqual(got, c.want) {
			t.Errorf("ReplyOffers(%q) = %q, want %q", c.text, got, c.want)
		}
	}
}
