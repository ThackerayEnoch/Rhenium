import './themes/classic/styles/styles.scss';
import './themes/classic/styles/tailwind.css';
import '@fortawesome/fontawesome-free/css/all.css';
import { createRheniumApp } from './app/createApp';

const root = document.querySelector<HTMLDivElement>('#app');

if (!root) {
  throw new Error('Missing application root element #app');
}

createRheniumApp().app.mount(root);
