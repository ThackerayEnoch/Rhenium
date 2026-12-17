import './index.css';
import { createRheniumApp } from './app/createApp';

const root = document.querySelector<HTMLDivElement>('#app');

if (!root) {
  throw new Error('Missing application root element #app');
}

createRheniumApp().app.mount(root);
