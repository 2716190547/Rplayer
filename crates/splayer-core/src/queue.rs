//! 队列项由宿主提供，可以携带曲目与播放来源。索引始终指向当前显示顺序。

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Navigation {
    Previous,
    Next,
    Ended,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Stay,
    Load(usize),
    Restart,
    NextFm,
}

pub struct Queue<T> {
    // 随机播放时只打乱下标。即使 A 和 C 指向同一首歌，两项的上下文也能各自恢复。
    items: Vec<T>,
    order: Option<Vec<usize>>,
    current: Option<usize>,
    pub repeat_one: bool,
    pub fm: bool,
}

impl<T> Queue<T> {
    pub fn new(items: Vec<T>, start: usize) -> Self {
        let current = items.len().checked_sub(1).map(|last| start.min(last));
        Self {
            items,
            order: None,
            current,
            repeat_one: false,
            fm: false,
        }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn current_index(&self) -> Option<usize> {
        self.current
    }

    pub fn is_shuffled(&self) -> bool {
        self.order.is_some()
    }

    pub fn current_slot(&self) -> Option<usize> {
        self.current.map(|index| self.slot(index))
    }

    pub fn items(&self) -> &[T] {
        &self.items
    }

    fn slot(&self, index: usize) -> usize {
        self.order.as_ref().map_or(index, |order| order[index])
    }

    pub fn get(&self, index: usize) -> Option<&T> {
        (index < self.len()).then(|| &self.items[self.slot(index)])
    }

    /// 只更新本次出现的队列项，恢复原顺序后仍保留新上下文。
    pub fn get_mut(&mut self, index: usize) -> Option<&mut T> {
        if index >= self.len() {
            return None;
        }
        let slot = self.slot(index);
        self.items.get_mut(slot)
    }

    pub fn current(&self) -> Option<&T> {
        self.current.and_then(|i| self.get(i))
    }

    pub fn select(&mut self, index: usize) -> Action {
        if index >= self.len() || (!self.fm && self.current == Some(index)) {
            return Action::Stay;
        }
        self.fm = false;
        self.current = Some(index);
        Action::Load(index)
    }

    /// 宿主按给定的上界返回 0..upper 中的随机数，测试可以重放相同的洗牌过程。
    pub fn shuffle(&mut self, mut pick: impl FnMut(usize) -> usize) {
        let Some(current) = self.current else { return };
        if self.len() <= 1 {
            return;
        }
        let order = self
            .order
            .get_or_insert_with(|| (0..self.items.len()).collect());
        // 先把当前项移到开头，保留其余项相对顺序，再对剩余部分做 Fisher-Yates。
        order[..=current].rotate_right(1);
        for i in (2..order.len()).rev() {
            let j = pick(i);
            assert!(j < i, "随机索引越界");
            order.swap(i, j + 1);
        }
        self.current = Some(0);
    }

    pub fn unshuffle(&mut self) {
        if let Some(order) = self.order.take() {
            self.current = self.current.map(|i| order[i]);
        }
    }

    pub fn insert(&mut self, index: usize, items: Vec<T>) {
        if items.is_empty() {
            return;
        }
        let at = index.min(self.len());
        let count = items.len();
        if let Some(order) = &mut self.order {
            let start = self.items.len();
            self.items.extend(items);
            order.splice(at..at, start..self.items.len());
        } else {
            self.items.splice(at..at, items);
        }
        self.current = Some(match self.current {
            Some(i) if i >= at => i + count,
            Some(i) => i,
            None => 0,
        });
    }

    pub fn move_item(&mut self, from: usize, to: usize) {
        if from == to || from >= self.len() || to >= self.len() {
            return;
        }
        if let Some(order) = &mut self.order {
            let slot = order.remove(from);
            order.insert(to, slot);
        } else {
            let item = self.items.remove(from);
            self.items.insert(to, item);
        }
        self.current = self.current.map(|i| match i {
            i if i == from => to,
            i if from < i && i <= to => i - 1,
            i if to <= i && i < from => i + 1,
            i => i,
        });
    }

    pub fn remove(&mut self, index: usize) -> Option<T> {
        if index >= self.len() {
            return None;
        }
        let slot = self.slot(index);
        if let Some(order) = &mut self.order {
            order.remove(index);
            for pos in order {
                if *pos > slot {
                    *pos -= 1;
                }
            }
        }
        let item = self.items.remove(slot);
        self.current = match self.current {
            _ if self.is_empty() => {
                self.order = None;
                None
            }
            Some(i) if index < i => Some(i - 1),
            Some(i) if i >= self.len() => Some(0),
            i => i,
        };
        Some(item)
    }

    /// 预载只读，不提前洗牌。宿主决定是否应用 DJ 过滤等偏好。
    pub fn candidate(&self, skip: impl Fn(&T) -> bool) -> Option<usize> {
        let current = self.current?;
        if self.fm || self.len() < 2 {
            return None;
        }
        let end = if self.order.is_some() {
            self.len()
        } else {
            self.len() + current + 1
        };
        (current + 1..end)
            .map(|i| i % self.len())
            .find(|&i| !skip(&self.items[self.slot(i)]))
    }

    /// 断网时按实际播放顺序向后找，绕过队尾后不再重试当前失败项。
    pub fn nearest_cached(&self, cached: impl Fn(&T) -> bool) -> Option<usize> {
        let current = self.current?;
        (current + 1..self.len())
            .chain(0..current)
            .find(|&i| cached(&self.items[self.slot(i)]))
    }

    pub fn navigate(
        &mut self,
        command: Navigation,
        mut pick: impl FnMut(usize) -> usize,
    ) -> Action {
        if self.fm {
            return if command == Navigation::Previous {
                Action::Stay
            } else {
                Action::NextFm
            };
        }
        let Some(current) = self.current else {
            return Action::Stay;
        };
        let next = match command {
            Navigation::Ended if self.repeat_one => return Action::Restart,
            Navigation::Previous => current.checked_sub(1).unwrap_or(self.len() - 1),
            _ if current + 1 < self.len() => current + 1,
            _ if self.order.is_some() && self.len() > 1 => {
                // 新一轮也要播放所有位置。上一轮末项可落在除首项以外的任意位置。
                self.shuffle(&mut pick);
                let shift = 1 + pick(self.len() - 1);
                self.order.as_mut().unwrap().rotate_left(shift);
                0
            }
            _ => 0,
        };
        self.current = Some(next);
        Action::Load(next)
    }
}
