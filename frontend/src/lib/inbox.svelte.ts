import { api } from './api';
import { workflow } from './workflow';

/** How much waits for us, as far as we know. Trouble with this is no news. */
class Inbox {
	tasks = $state(0);
	unread = $state(0);

	async refresh() {
		const [tasks, news] = await Promise.allSettled([
			workflow.tasks(),
			api.notifications({ limit: 0 })
		]);
		if (tasks.status === 'fulfilled') this.tasks = tasks.value.length;
		if (news.status === 'fulfilled') this.unread = news.value.unread;
	}

	/** Look again every minute, and when somebody comes back to the page. */
	watch(): () => void {
		const look = () => {
			if (!document.hidden) this.refresh();
		};
		const timer = setInterval(look, 60_000);
		document.addEventListener('visibilitychange', look);
		return () => {
			clearInterval(timer);
			document.removeEventListener('visibilitychange', look);
		};
	}
}

export const inbox = new Inbox();
