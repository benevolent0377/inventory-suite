import { useEffect, useRef, useState } from "react";

export default function TabbedCard({ tabs, style, className, defaultTab = 0 }) {
  const [active, setActive] = useState(defaultTab);
  const tabRefs = useRef([]);

  useEffect(() => {
    setActive(defaultTab);
  }, [defaultTab]);

  useEffect(() => {
    // Keep the selected tab visible when the tab list scrolls horizontally.
    tabRefs.current[active]?.scrollIntoView({ block: "nearest", inline: "nearest" });
  }, [active]);

  function selectTab(index) {
    setActive(index);
    tabRefs.current[index]?.focus();
  }

  function handleKeyDown(event) {
    if (!tabs.length) return;
    if (event.key === "ArrowRight") {
      event.preventDefault();
      selectTab((active + 1) % tabs.length);
    } else if (event.key === "ArrowLeft") {
      event.preventDefault();
      selectTab((active - 1 + tabs.length) % tabs.length);
    } else if (event.key === "Home") {
      event.preventDefault();
      selectTab(0);
    } else if (event.key === "End") {
      event.preventDefault();
      selectTab(tabs.length - 1);
    }
  }

  const current = tabs[active] || tabs[0];

  return (
    <section className={`tabbed-card${className ? ` ${className}` : ""}`} style={style}>
      <div className="tab-list" role="tablist" aria-label="Sections" onKeyDown={handleKeyDown}>
        {tabs.map((tab, index) => (
          <button
            key={tab.label}
            type="button"
            role="tab"
            aria-selected={index === active}
            tabIndex={index === active ? 0 : -1}
            ref={(element) => { tabRefs.current[index] = element; }}
            className={index === active ? "tab-button active" : "tab-button"}
            onClick={() => setActive(index)}
          >
            {tab.label}
          </button>
        ))}
      </div>
      <div className="tab-content" role="tabpanel">
        {current ? current.content : null}
      </div>
    </section>
  );
}
