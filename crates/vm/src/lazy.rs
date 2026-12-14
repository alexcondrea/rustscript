//! Bytes a host reads only when a program first looks at them: the body of
//! a request to a server, which `Http.proxy` can pass on as it arrives
//! instead. A program never sees the difference: every place a field value
//! leaves its struct, or a value is walked whole, settles it first.

use std::io::Read;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::Value;

/// How many sources are alive; the arguments of a host call are only
/// searched for lazy values while some are.
static ALIVE: AtomicUsize = AtomicUsize::new(0);

type Reader = Box<dyn Read + Send + 'static>;

enum State {
    /// `reader` still has bytes; `read` holds those it already gave.
    Reading {
        reader: Reader,
        read: Vec<u8>,
    },
    Read(Arc<Vec<u8>>),
    Failed {
        read: Arc<Vec<u8>>,
        message: String,
    },
}

/// The bytes behind one or more lazy fields: read once, kept for every
/// later look.
pub struct LazySource {
    state: Mutex<State>,
}

impl LazySource {
    pub fn new(reader: impl Read + Send + 'static) -> Arc<Self> {
        ALIVE.fetch_add(1, Ordering::Relaxed);
        Arc::new(Self {
            state: Mutex::new(State::Reading {
                reader: Box::new(reader),
                read: Vec::new(),
            }),
        })
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, State> {
        self.state
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// All the bytes, read to the end now if they were not yet; the error
    /// of the reader when it failed.
    pub fn bytes(&self) -> Result<Arc<Vec<u8>>, String> {
        let mut state = self.lock();
        if let State::Reading { reader, read } = &mut *state {
            let outcome = reader.read_to_end(read);
            let read = Arc::new(std::mem::take(read));
            *state = match outcome {
                Ok(_) => State::Read(read),
                Err(e) => State::Failed {
                    read,
                    message: e.to_string(),
                },
            };
        }
        match &*state {
            State::Read(bytes) => Ok(Arc::clone(bytes)),
            State::Failed { message, .. } => Err(message.clone()),
            State::Reading { .. } => unreachable!("read to the end above"),
        }
    }

    /// The bytes from `offset` on into `buf`, read from the reader as far
    /// as they were not yet: a stream of them that keeps what it passes,
    /// so a later look still sees them all.
    pub fn read_at(&self, offset: usize, buf: &mut [u8]) -> std::io::Result<usize> {
        if buf.is_empty() {
            return Ok(0);
        }
        let mut state = self.lock();
        loop {
            match &mut *state {
                State::Read(bytes) => return Ok(copy_from(bytes, offset, buf)),
                State::Failed { read, .. } if offset < read.len() => {
                    return Ok(copy_from(read, offset, buf));
                }
                State::Failed { message, .. } => {
                    return Err(std::io::Error::other(message.clone()));
                }
                State::Reading { read, .. } if offset < read.len() => {
                    return Ok(copy_from(read, offset, buf));
                }
                State::Reading { reader, read } => {
                    let start = read.len();
                    read.resize(start + buf.len(), 0);
                    let got = reader.read(&mut read[start..]);
                    read.truncate(start + *got.as_ref().unwrap_or(&0));
                    match got {
                        Ok(0) => {
                            let read = Arc::new(std::mem::take(read));
                            *state = State::Read(read);
                        }
                        Ok(_) => {}
                        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                        Err(e) => {
                            let read = Arc::new(std::mem::take(read));
                            *state = State::Failed {
                                read,
                                message: e.to_string(),
                            };
                            return Err(e);
                        }
                    }
                }
            }
        }
    }

    /// All the bytes when they were read to the end already.
    pub fn read_whole(&self) -> Option<Arc<Vec<u8>>> {
        match &*self.lock() {
            State::Read(bytes) => Some(Arc::clone(bytes)),
            _ => None,
        }
    }

    /// Why reading failed, once it did.
    pub fn failure(&self) -> Option<String> {
        match &*self.lock() {
            State::Failed { message, .. } => Some(message.clone()),
            _ => None,
        }
    }
}

fn copy_from(bytes: &[u8], offset: usize, buf: &mut [u8]) -> usize {
    let n = buf.len().min(bytes.len().saturating_sub(offset));
    buf[..n].copy_from_slice(&bytes[offset..offset + n]);
    n
}

impl Drop for LazySource {
    fn drop(&mut self) {
        ALIVE.fetch_sub(1, Ordering::Relaxed);
    }
}

/// A field whose value is the bytes of `source`, as `Bytes` or as text.
pub struct LazyField {
    pub source: Arc<LazySource>,
    text: bool,
    settled: OnceLock<Value>,
}

impl std::fmt::Debug for LazyField {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(if self.text { "LazyText" } else { "LazyBytes" })
    }
}

impl LazyField {
    /// The field as text: the bytes as UTF-8, a broken sequence replaced.
    pub fn text(source: &Arc<LazySource>) -> Value {
        Self::value(source, true)
    }

    /// The field as `Bytes`.
    pub fn bytes(source: &Arc<LazySource>) -> Value {
        Self::value(source, false)
    }

    fn value(source: &Arc<LazySource>, text: bool) -> Value {
        Value::Lazy(Arc::new(Self {
            source: Arc::clone(source),
            text,
            settled: OnceLock::new(),
        }))
    }

    /// The value the field stands for.
    pub fn settle(&self) -> Result<Value, String> {
        if let Some(value) = self.settled.get() {
            return Ok(value.clone());
        }
        let bytes = self.source.bytes()?;
        Ok(self
            .settled
            .get_or_init(|| {
                if self.text {
                    Value::String(Arc::new(String::from_utf8_lossy(&bytes).into_owned()))
                } else {
                    Value::Bytes(bytes)
                }
            })
            .clone())
    }

    /// The value, or an empty one where no error can be told: the server
    /// answers a request whose body failed with `400` whatever the
    /// program made of it.
    pub fn settle_or_empty(&self) -> Value {
        self.settle().unwrap_or_else(|_| {
            if self.text {
                Value::String(Arc::new(String::new()))
            } else {
                Value::Bytes(Arc::new(Vec::new()))
            }
        })
    }

    pub fn is_text(&self) -> bool {
        self.text
    }
}

/// `value` with every lazy field in it settled; `None` when it has none,
/// so a call without one copies nothing.
pub(crate) fn settle_deep(value: &Value) -> Result<Option<Value>, String> {
    Ok(Some(match value {
        Value::Lazy(field) => field.settle()?,
        Value::Struct(s) => {
            let Some(fields) = settle_all(s.fields.iter().map(|(_, v)| v))? else {
                return Ok(None);
            };
            let mut s = (**s).clone();
            for ((_, slot), value) in s.fields.iter_mut().zip(fields) {
                *slot = value;
            }
            Value::Struct(Arc::new(s))
        }
        Value::List(items) => match settle_all(items.iter())? {
            Some(items) => Value::List(Arc::new(items)),
            None => return Ok(None),
        },
        Value::Tuple(items) => match settle_all(items.iter())? {
            Some(items) => Value::Tuple(Arc::new(items)),
            None => return Ok(None),
        },
        Value::Map(entries) => {
            let keys = settle_all(entries.keys())?;
            let values = settle_all(entries.values())?;
            if keys.is_none() && values.is_none() {
                return Ok(None);
            }
            let keys = keys.unwrap_or_else(|| entries.keys().cloned().collect());
            let values = values.unwrap_or_else(|| entries.values().cloned().collect());
            Value::Map(Arc::new(crate::map_keeping_first(
                keys.into_iter().zip(values),
            )))
        }
        Value::Option(Some(inner)) => match settle_deep(inner)? {
            Some(inner) => Value::Option(Some(Box::new(inner))),
            None => return Ok(None),
        },
        Value::Result { is_ok, val } => match settle_deep(val)? {
            Some(val) => Value::Result {
                is_ok: *is_ok,
                val: Box::new(val),
            },
            None => return Ok(None),
        },
        Value::Enum(e) => {
            let settled = match &e.data {
                crate::EnumData::Unit => None,
                crate::EnumData::Tuple(values) => {
                    settle_all(values.iter())?.map(crate::EnumData::Tuple)
                }
                crate::EnumData::Struct(fields) => {
                    settle_all(fields.iter().map(|(_, v)| v))?.map(|values| {
                        crate::EnumData::Struct(
                            fields.iter().map(|(k, _)| k.clone()).zip(values).collect(),
                        )
                    })
                }
            };
            let Some(data) = settled else {
                return Ok(None);
            };
            Value::Enum(Arc::new(crate::EnumVal {
                enum_name: e.enum_name.clone(),
                variant: e.variant.clone(),
                data,
            }))
        }
        Value::Closure(cl) => match settle_all(cl.captures.iter())? {
            Some(captures) => Value::Closure(Arc::new(crate::ClosureVal {
                func_id: cl.func_id,
                captures,
            })),
            None => return Ok(None),
        },
        _ => return Ok(None),
    }))
}

/// `values` settled, when any of them had a lazy field.
fn settle_all<'a>(
    values: impl Iterator<Item = &'a Value> + Clone,
) -> Result<Option<Vec<Value>>, String> {
    let mut settled: Option<Vec<Value>> = None;
    for (index, value) in values.clone().enumerate() {
        if let Some(value) = settle_deep(value)? {
            let list = settled.get_or_insert_with(|| values.clone().take(index).cloned().collect());
            list.push(value);
        } else if let Some(list) = &mut settled {
            list.push(value.clone());
        }
    }
    Ok(settled)
}

/// `args` with every lazy field settled, or `None` when there is none.
pub(crate) fn settle_args(args: &[Value]) -> Result<Option<Vec<Value>>, String> {
    if ALIVE.load(Ordering::Relaxed) == 0 {
        return Ok(None);
    }
    settle_all(args.iter())
}
