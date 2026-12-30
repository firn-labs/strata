/** A short message about something that just happened, shown for a while. */
class Notice {
	text = $state('');
	problem = $state(false);
	#timer: ReturnType<typeof setTimeout> | undefined;

	show(text: string, problem = false) {
		this.text = text;
		this.problem = problem;
		clearTimeout(this.#timer);
		if (!problem) this.#timer = setTimeout(() => this.clear(), 6000);
	}

	clear() {
		this.text = '';
	}
}

export const notice = new Notice();
